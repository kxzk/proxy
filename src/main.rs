use std::error::Error;
use std::ffi::CString;
use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice, HidError};
use proxy::actions::{ActionExecutor, accessibility_is_trusted};
use proxy::controller::ControllerReport;
use proxy::mappings::{ActionEvent, InputMapper};

const CONTROLLER_VENDOR_ID: u16 = 0x2dc8;
const DINPUT_PRODUCT_ID: u16 = 0x301d;
const XINPUT_PRODUCT_ID: u16 = 0x310a;
const GAMEPAD_USAGE_PAGE: u16 = 0x0001;
const GAMEPAD_USAGE: u16 = 0x0005;
const MAX_HID_REPORT_LENGTH: usize = 128;
const READ_TIMEOUT_MILLISECONDS: i32 = 20;
const RECONNECT_DELAY: Duration = Duration::from_secs(1);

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

    log_message("PROXY daemon started. Press Control-C to stop.");
    if !accessibility_is_trusted() {
        eprintln!(
            "macOS Accessibility access is not enabled. Controller input will be detected, but keyboard-based actions can be blocked."
        );
    }

    while !shutdown_requested.load(Ordering::Relaxed) {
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
                        ) {
                            eprintln!("controller connection ended: {error}");
                        }
                    }
                    Err(error) => eprintln!("could not open controller: {error}"),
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
            eprintln!(
                "controller is in Windows/XInput mode; reconnect it while holding B to select Android/DInput mode"
            );
        }
        ControllerStatus::Disconnected => {
            eprintln!("waiting for the 8BitDo Ultimate 2C Wired Controller");
        }
    }

    *reported_status = Some(current_status);
}

fn monitor_controller(
    device: &HidDevice,
    action_executor: &mut ActionExecutor,
    shutdown_requested: &AtomicBool,
) -> Result<(), HidError> {
    let mut input_mapper: InputMapper = InputMapper::default();
    let mut report_buffer: [u8; MAX_HID_REPORT_LENGTH] = [0; MAX_HID_REPORT_LENGTH];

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

        if bytes_read > 0
            && let Some(report) = ControllerReport::parse(&report_buffer[..bytes_read])
        {
            execute_events(action_executor, input_mapper.update(&report, now));
        }

        execute_events(action_executor, input_mapper.tick(now));
    }

    release_active_inputs(action_executor);
    Ok(())
}

fn release_active_inputs(action_executor: &mut ActionExecutor) {
    if let Err(error) = action_executor.release_active_inputs() {
        eprintln!("could not release active controller inputs: {error}");
    }
}

fn execute_events(action_executor: &mut ActionExecutor, events: Vec<ActionEvent>) {
    for event in events {
        match action_executor.execute(event) {
            Ok(message) => log_message(message),
            Err(error) => eprintln!("controller action failed: {error}"),
        }
    }
}

fn log_message(message: &str) {
    println!("{message}");
    if let Err(error) = io::stdout().flush() {
        eprintln!("could not flush the daemon log: {error}");
    }
}
