use std::error::Error;
use std::ffi::CString;
use std::fmt;
use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice, HidError};
use proxy::actions::{ActionExecutor, accessibility_is_trusted};
use proxy::controller::ControllerReport;
use proxy::mappings::{ActionEvent, InputMapper};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const CONTROLLER_VENDOR_ID: u16 = 0x2dc8;
const DINPUT_PRODUCT_ID: u16 = 0x301d;
const XINPUT_PRODUCT_ID: u16 = 0x310a;
const GAMEPAD_USAGE_PAGE: u16 = 0x0001;
const GAMEPAD_USAGE: u16 = 0x0005;
const MAX_HID_REPORT_LENGTH: usize = 128;
const READ_TIMEOUT_MILLISECONDS: i32 = 20;
const RECONNECT_DELAY: Duration = Duration::from_secs(1);
const READ_GAP_SAMPLE_CAPACITY: usize = 65_536;
const ACTION_DURATION_SAMPLE_CAPACITY: usize = 4_096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ControllerStatus {
    Ready,
    XInputMode,
    Disconnected,
}

enum ControllerAvailability {
    Ready(CString),
    XInputMode,
    Disconnected,
}

struct DurationRing<const CAPACITY: usize> {
    nanoseconds: Vec<u64>,
    next_index: usize,
}

impl<const CAPACITY: usize> Default for DurationRing<CAPACITY> {
    fn default() -> Self {
        Self {
            nanoseconds: Vec::with_capacity(CAPACITY),
            next_index: 0,
        }
    }
}

impl<const CAPACITY: usize> DurationRing<CAPACITY> {
    fn push(&mut self, duration: Duration) {
        let nanoseconds = u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX);
        if self.nanoseconds.len() < CAPACITY {
            self.nanoseconds.push(nanoseconds);
        } else {
            self.nanoseconds[self.next_index] = nanoseconds;
            self.next_index = (self.next_index + 1) % CAPACITY;
        }
    }

    fn summary(&self) -> Option<DurationSummary> {
        let mut sorted_nanoseconds = self.nanoseconds.clone();
        sorted_nanoseconds.sort_unstable();
        let maximum = *sorted_nanoseconds.last()?;

        Some(DurationSummary {
            sample_count: sorted_nanoseconds.len(),
            median: percentile(&sorted_nanoseconds, 50),
            p95: percentile(&sorted_nanoseconds, 95),
            p99: percentile(&sorted_nanoseconds, 99),
            maximum,
        })
    }
}

struct DurationSummary {
    sample_count: usize,
    median: u64,
    p95: u64,
    p99: u64,
    maximum: u64,
}

#[derive(Default)]
struct StallMetrics {
    previous_read_return_at: Option<Instant>,
    read_gaps: DurationRing<READ_GAP_SAMPLE_CAPACITY>,
    action_durations: DurationRing<ACTION_DURATION_SAMPLE_CAPACITY>,
}

impl StallMetrics {
    const fn begin_controller_session(&mut self) {
        self.previous_read_return_at = None;
    }

    fn record_read_return(&mut self, returned_at: Instant) {
        if let Some(previous_return_at) = self.previous_read_return_at {
            self.read_gaps
                .push(returned_at.saturating_duration_since(previous_return_at));
        }
        self.previous_read_return_at = Some(returned_at);
    }

    fn record_action_duration(&mut self, duration: Duration) {
        self.action_durations.push(duration);
    }

    fn log_summary(&self) {
        log_duration_summary("HID read gap", self.read_gaps.summary());
        log_duration_summary("action execution", self.action_durations.summary());
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let shutdown_requested = Arc::new(AtomicBool::new(false));
    let shutdown_flag = Arc::clone(&shutdown_requested);
    let main_thread = thread::current();
    ctrlc::set_handler(move || {
        shutdown_flag.store(true, Ordering::Relaxed);
        main_thread.unpark();
    })?;

    let mut hid_api: HidApi = HidApi::new()?;
    let mut action_executor: ActionExecutor = ActionExecutor::new()?;
    let mut reported_status: Option<ControllerStatus> = None;
    let mut stall_metrics = StallMetrics::default();

    log_message("PROXY daemon started. Press Control-C to stop.");
    if !accessibility_is_trusted() {
        log_error(
            "macOS Accessibility access is not enabled. Controller input will be detected, but keyboard-based actions will return an error.",
        );
    }

    while !shutdown_requested.load(Ordering::Relaxed) {
        report_background_errors(&mut action_executor);
        hid_api.refresh_devices()?;

        match locate_controller(&hid_api) {
            ControllerAvailability::Ready(path) => {
                report_status_change(&mut reported_status, ControllerStatus::Ready);

                match hid_api.open_path(&path) {
                    Ok(device) => {
                        if let Err(error) = monitor_controller(
                            &device,
                            &mut action_executor,
                            shutdown_requested.as_ref(),
                            &mut stall_metrics,
                        ) {
                            log_error(format_args!("controller connection ended: {error}"));
                        }
                    }
                    Err(error) => log_error(format_args!("could not open controller: {error}")),
                }

                reported_status = None;
            }
            ControllerAvailability::XInputMode => {
                report_status_change(&mut reported_status, ControllerStatus::XInputMode);
                thread::park_timeout(RECONNECT_DELAY);
            }
            ControllerAvailability::Disconnected => {
                report_status_change(&mut reported_status, ControllerStatus::Disconnected);
                thread::park_timeout(RECONNECT_DELAY);
            }
        }
    }

    report_background_errors(&mut action_executor);
    stall_metrics.log_summary();
    action_executor.release_active_inputs()?;
    log_message("PROXY daemon stopped.");
    Ok(())
}

fn locate_controller(hid_api: &HidApi) -> ControllerAvailability {
    let mut found_xinput_mode: bool = false;

    for device_info in hid_api
        .device_list()
        .filter(|device_info: &&DeviceInfo| device_info.vendor_id() == CONTROLLER_VENDOR_ID)
    {
        if is_dinput_gamepad(device_info) {
            return ControllerAvailability::Ready(device_info.path().to_owned());
        }

        if device_info.product_id() == XINPUT_PRODUCT_ID {
            found_xinput_mode = true;
        }
    }

    if found_xinput_mode {
        ControllerAvailability::XInputMode
    } else {
        ControllerAvailability::Disconnected
    }
}

fn is_dinput_gamepad(device_info: &DeviceInfo) -> bool {
    device_info.product_id() == DINPUT_PRODUCT_ID
        && device_info.usage_page() == GAMEPAD_USAGE_PAGE
        && device_info.usage() == GAMEPAD_USAGE
}

fn report_status_change(
    reported_status: &mut Option<ControllerStatus>,
    current_status: ControllerStatus,
) {
    if *reported_status == Some(current_status) {
        return;
    }

    match current_status {
        ControllerStatus::Ready => {
            log_message("8BitDo controller connected. All configured mappings are active.");
        }
        ControllerStatus::XInputMode => {
            log_error(
                "controller is in Windows/XInput mode; reconnect it while holding B to select Android/DInput mode",
            );
        }
        ControllerStatus::Disconnected => {
            log_error("waiting for the 8BitDo Ultimate 2C Wired Controller");
        }
    }

    *reported_status = Some(current_status);
}

fn monitor_controller(
    device: &HidDevice,
    action_executor: &mut ActionExecutor,
    shutdown_requested: &AtomicBool,
    stall_metrics: &mut StallMetrics,
) -> Result<(), HidError> {
    let mut input_mapper: InputMapper = InputMapper::default();
    let mut report_buffer: [u8; MAX_HID_REPORT_LENGTH] = [0; MAX_HID_REPORT_LENGTH];
    stall_metrics.begin_controller_session();

    while !shutdown_requested.load(Ordering::Relaxed) {
        let bytes_read: usize =
            match device.read_timeout(&mut report_buffer, READ_TIMEOUT_MILLISECONDS) {
                Ok(bytes_read) => bytes_read,
                Err(error) => {
                    release_active_inputs(action_executor);
                    return Err(error);
                }
            };
        let now: Instant = Instant::now();
        stall_metrics.record_read_return(now);
        report_background_errors(action_executor);

        if bytes_read > 0
            && let Some(report) = ControllerReport::parse(&report_buffer[..bytes_read])
        {
            execute_events(
                action_executor,
                input_mapper.update(&report, now),
                stall_metrics,
            );
        }

        execute_events(action_executor, input_mapper.tick(now), stall_metrics);
    }

    release_active_inputs(action_executor);
    Ok(())
}

fn release_active_inputs(action_executor: &mut ActionExecutor) {
    if let Err(error) = action_executor.release_active_inputs() {
        log_error(format_args!(
            "could not release active controller inputs: {error}"
        ));
    }
}

fn execute_events(
    action_executor: &mut ActionExecutor,
    events: Vec<ActionEvent>,
    stall_metrics: &mut StallMetrics,
) {
    for event in events {
        let input_label = event.input_label();
        let started_at = Instant::now();
        let result = action_executor.execute(event);
        let execution_duration = started_at.elapsed();
        stall_metrics.record_action_duration(execution_duration);

        match result {
            Ok(message) => log_message(format_args!(
                "{input_label}: {message} [execute={:.3} ms]",
                duration_milliseconds(execution_duration)
            )),
            Err(error) => log_error(format_args!(
                "{input_label}: controller action failed after {:.3} ms: {error}",
                duration_milliseconds(execution_duration)
            )),
        }
    }
}

fn report_background_errors(action_executor: &mut ActionExecutor) {
    for error in action_executor.reap_background_processes() {
        log_error(format_args!("deferred application open failed: {error}"));
    }
}

fn percentile(sorted_nanoseconds: &[u64], percentile: usize) -> u64 {
    let index = (sorted_nanoseconds.len() - 1) * percentile / 100;
    sorted_nanoseconds[index]
}

fn log_duration_summary(label: &str, summary: Option<DurationSummary>) {
    let Some(summary) = summary else {
        log_message(format_args!("timing summary: {label}: no samples"));
        return;
    };

    log_message(format_args!(
        "timing summary: {label}: count={} median={:.3} ms p95={:.3} ms p99={:.3} ms max={:.3} ms",
        summary.sample_count,
        nanoseconds_milliseconds(summary.median),
        nanoseconds_milliseconds(summary.p95),
        nanoseconds_milliseconds(summary.p99),
        nanoseconds_milliseconds(summary.maximum)
    ));
}

fn duration_milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn nanoseconds_milliseconds(nanoseconds: u64) -> f64 {
    duration_milliseconds(Duration::from_nanos(nanoseconds))
}

fn log_message(message: impl fmt::Display) {
    write_log_line(io::stdout(), "INFO", message);
}

fn log_error(message: impl fmt::Display) {
    write_log_line(io::stderr(), "ERROR", message);
}

fn write_log_line(mut output: impl Write, level: &str, message: impl fmt::Display) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "unknown-time".to_owned());
    if let Err(error) = writeln!(output, "{timestamp} {level} {message}") {
        eprintln!("could not write daemon log: {error}");
        return;
    }
    if let Err(error) = output.flush() {
        eprintln!("could not flush daemon log: {error}");
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::DurationRing;

    #[test]
    fn duration_ring_keeps_only_the_newest_samples() {
        let mut samples: DurationRing<3> = DurationRing::default();
        for milliseconds in 1..=5 {
            samples.push(Duration::from_millis(milliseconds));
        }

        let summary = samples.summary().expect("duration summary");
        assert_eq!(summary.sample_count, 3);
        assert_eq!(summary.median, 4_000_000);
        assert_eq!(summary.maximum, 5_000_000);
    }
}
