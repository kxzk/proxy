use std::ffi::c_void;
use std::io;
use std::process::{Child, Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use objc2::rc::autoreleasepool;
#[cfg(target_os = "macos")]
use objc2_app_kit::NSWorkspace;
#[cfg(target_os = "macos")]
use objc2_foundation::{NSDate, NSRunLoop};

pub(super) const CODEX_BUNDLE_IDENTIFIER: &str = "com.openai.codex";
pub(super) const CHROME_BUNDLE_IDENTIFIER: &str = "com.google.Chrome";
pub(super) const SLACK_BUNDLE_IDENTIFIER: &str = "com.tinyspeck.slackmacgap";

const KEY_PRESS_DURATION: Duration = Duration::from_millis(12);
const FRONTMOST_POLL_INTERVAL: Duration = Duration::from_millis(2);
const KEY_CODE_A: u16 = 0x00;
const KEY_CODE_S: u16 = 0x01;
const KEY_CODE_D: u16 = 0x02;
const KEY_CODE_E: u16 = 0x0e;
const KEY_CODE_O: u16 = 0x1f;
const KEY_CODE_I: u16 = 0x22;
const KEY_CODE_P: u16 = 0x23;
const KEY_CODE_N: u16 = 0x2d;
const KEY_CODE_DELETE: u16 = 0x33;
const KEY_CODE_COMMAND: u16 = 0x37;
const KEY_CODE_OPTION: u16 = 0x3a;
const KEY_CODE_CONTROL: u16 = 0x3b;
const CONTROL_FLAG: u64 = 1 << 18;
const OPTION_FLAG: u64 = 1 << 19;
const COMMAND_FLAG: u64 = 1 << 20;
const HID_EVENT_TAP: u32 = 0;
const PIXEL_SCROLL_EVENT_UNIT: u32 = 0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct KeyboardShortcut {
    key_code: u16,
    flags: u64,
}

pub(super) const REALTIME_VOICE_SHORTCUT: KeyboardShortcut = KeyboardShortcut {
    key_code: KEY_CODE_I,
    flags: COMMAND_FLAG | OPTION_FLAG,
};
pub(super) const END_REALTIME_VOICE_SHORTCUT: KeyboardShortcut = KeyboardShortcut {
    key_code: KEY_CODE_E,
    flags: COMMAND_FLAG | CONTROL_FLAG | OPTION_FLAG,
};
pub(super) const SUBMIT_MESSAGE_SHORTCUT: KeyboardShortcut = KeyboardShortcut {
    key_code: KEY_CODE_S,
    flags: COMMAND_FLAG | CONTROL_FLAG | OPTION_FLAG,
};
pub(super) const NEW_TASK_SHORTCUT: KeyboardShortcut = KeyboardShortcut {
    key_code: KEY_CODE_N,
    flags: COMMAND_FLAG,
};
pub(super) const NEW_STANDALONE_TASK_SHORTCUT: KeyboardShortcut = KeyboardShortcut {
    key_code: KEY_CODE_O,
    flags: COMMAND_FLAG | OPTION_FLAG,
};
pub(super) const TOGGLE_PIN_SHORTCUT: KeyboardShortcut = KeyboardShortcut {
    key_code: KEY_CODE_P,
    flags: COMMAND_FLAG | OPTION_FLAG,
};
pub(super) const SELECT_ALL_SHORTCUT: KeyboardShortcut = KeyboardShortcut {
    key_code: KEY_CODE_A,
    flags: COMMAND_FLAG,
};
pub(super) const DELETE_SHORTCUT: KeyboardShortcut = KeyboardShortcut {
    key_code: KEY_CODE_DELETE,
    flags: 0,
};
const DICTATION_HOLD_SHORTCUT: KeyboardShortcut = KeyboardShortcut {
    key_code: KEY_CODE_D,
    flags: COMMAND_FLAG | CONTROL_FLAG | OPTION_FLAG,
};

#[cfg(target_os = "macos")]
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn CGEventCreateKeyboardEvent(
        source: *const c_void,
        virtual_key: u16,
        key_down: bool,
    ) -> *mut c_void;
    fn CGEventCreateScrollWheelEvent(
        source: *const c_void,
        units: u32,
        wheel_count: u32,
        wheel_1: i32,
        ...
    ) -> *mut c_void;
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventPost(tap: u32, event: *mut c_void);
}

#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: *const c_void);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct KeyboardEvent {
    key_code: u16,
    flags: u64,
    key_down: bool,
}

struct PendingOpenProcess {
    child: Child,
    operation: String,
}

#[derive(Default)]
pub(super) struct MacOsEventSink {
    dictation_hold_active: bool,
    pending_open_processes: Vec<PendingOpenProcess>,
}

impl MacOsEventSink {
    pub(super) fn set_dictation_hold(&mut self, is_pressed: bool) -> io::Result<()> {
        self.transition_dictation_hold_with(is_pressed, post_keyboard_event)
    }

    pub(super) fn release_active_inputs(&mut self) -> io::Result<()> {
        self.set_dictation_hold(false)
    }

    pub(super) fn press_shortcut(&mut self, shortcut: KeyboardShortcut) -> io::Result<()> {
        post_shortcut_event(shortcut, true)?;
        thread::sleep(KEY_PRESS_DURATION);

        if let Err(release_error) = post_shortcut_event(shortcut, false) {
            let retry_result = post_shortcut_event(shortcut, false);
            return Err(match retry_result {
                Ok(()) => release_error,
                Err(retry_error) => io::Error::other(format!(
                    "shortcut release failed: {release_error}; retry failed: {retry_error}"
                )),
            });
        }
        Ok(())
    }

    pub(super) fn post_scroll(&mut self, vertical_delta: i32) -> io::Result<()> {
        post_scroll_event(vertical_delta)
    }

    pub(super) fn open_bundle(&mut self, bundle_identifier: &str) -> io::Result<()> {
        run_open(["-b", bundle_identifier])
    }

    pub(super) fn spawn_bundle(&mut self, bundle_identifier: &str) -> io::Result<()> {
        self.spawn_open(
            ["-b", bundle_identifier],
            format!("open application {bundle_identifier}"),
        )
    }

    pub(super) fn spawn_url(&mut self, url: &str) -> io::Result<()> {
        self.spawn_open([url], "open URL".to_owned())
    }

    pub(super) fn frontmost_bundle_id(&self) -> Option<String> {
        frontmost_bundle_id()
    }

    pub(super) fn wait_for_frontmost(
        &self,
        bundle_identifier: &str,
        deadline: Duration,
    ) -> io::Result<()> {
        wait_for_frontmost(bundle_identifier, deadline)
    }

    pub(super) fn reap_open_processes(&mut self) -> Vec<io::Error> {
        let mut errors: Vec<io::Error> = Vec::new();
        self.pending_open_processes.retain_mut(|pending_process| {
            match pending_process.child.try_wait() {
                Ok(None) => true,
                Ok(Some(status)) if status.success() => false,
                Ok(Some(status)) => {
                    errors.push(io::Error::other(format!(
                        "{} exited with status {status}",
                        pending_process.operation
                    )));
                    false
                }
                Err(error) => {
                    errors.push(io::Error::other(format!(
                        "could not reap {}: {error}",
                        pending_process.operation
                    )));
                    false
                }
            }
        });
        errors
    }

    fn spawn_open<const ARGUMENT_COUNT: usize>(
        &mut self,
        arguments: [&str; ARGUMENT_COUNT],
        operation: String,
    ) -> io::Result<()> {
        let child = Command::new("/usr/bin/open").args(arguments).spawn()?;
        self.pending_open_processes
            .push(PendingOpenProcess { child, operation });
        Ok(())
    }

    fn transition_dictation_hold_with(
        &mut self,
        is_pressed: bool,
        mut post_event: impl FnMut(KeyboardEvent) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.dictation_hold_active == is_pressed {
            return Ok(());
        }

        if is_pressed {
            for event in dictation_keyboard_events(true) {
                if let Err(press_error) = post_event(event) {
                    let cleanup_result =
                        post_all_keyboard_events(dictation_keyboard_events(false), &mut post_event);
                    self.dictation_hold_active = cleanup_result.is_err();
                    return Err(match cleanup_result {
                        Ok(()) => press_error,
                        Err(cleanup_error) => io::Error::other(format!(
                            "dictation press failed: {press_error}; cleanup failed: {cleanup_error}"
                        )),
                    });
                }
            }
            self.dictation_hold_active = true;
            Ok(())
        } else {
            let release_result =
                post_all_keyboard_events(dictation_keyboard_events(false), &mut post_event);
            if release_result.is_ok() {
                self.dictation_hold_active = false;
            }
            release_result
        }
    }
}

impl Drop for MacOsEventSink {
    fn drop(&mut self) {
        let _ = self.release_active_inputs();
    }
}

fn run_open<const ARGUMENT_COUNT: usize>(arguments: [&str; ARGUMENT_COUNT]) -> io::Result<()> {
    let status: ExitStatus = Command::new("/usr/bin/open").args(arguments).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "open exited with status {status}"
        )))
    }
}

#[must_use]
pub fn accessibility_is_trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: AXIsProcessTrusted takes no arguments and returns a macOS Boolean.
        unsafe { AXIsProcessTrusted() }
    }

    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub(super) fn frontmost_bundle_id() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        // NSWorkspace delivers frontmost-application changes through the main run loop.
        // Drain pending notifications before reading the cached application value.
        run_current_run_loop(Duration::ZERO);
        autoreleasepool(|_| {
            NSWorkspace::sharedWorkspace()
                .frontmostApplication()?
                .bundleIdentifier()
                .map(|bundle_identifier| bundle_identifier.to_string())
        })
    }

    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

pub(super) fn wait_for_frontmost(bundle_identifier: &str, deadline: Duration) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let started_at = Instant::now();
        loop {
            if frontmost_bundle_id().as_deref() == Some(bundle_identifier) {
                return Ok(());
            }

            let elapsed = started_at.elapsed();
            if elapsed >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "application {bundle_identifier} did not become frontmost within {} ms",
                        deadline.as_millis()
                    ),
                ));
            }

            let remaining = deadline.checked_sub(elapsed).unwrap_or_default();
            run_current_run_loop(FRONTMOST_POLL_INTERVAL.min(remaining));
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (bundle_identifier, deadline);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "frontmost application checks are implemented only for macOS",
        ))
    }
}

#[cfg(target_os = "macos")]
fn run_current_run_loop(duration: Duration) {
    autoreleasepool(|_| {
        let limit_date = NSDate::dateWithTimeIntervalSinceNow(duration.as_secs_f64());
        NSRunLoop::currentRunLoop().runUntilDate(&limit_date);
    });
}

const fn dictation_keyboard_events(is_pressed: bool) -> [KeyboardEvent; 4] {
    if is_pressed {
        [
            KeyboardEvent {
                key_code: KEY_CODE_COMMAND,
                flags: COMMAND_FLAG,
                key_down: true,
            },
            KeyboardEvent {
                key_code: KEY_CODE_CONTROL,
                flags: COMMAND_FLAG | CONTROL_FLAG,
                key_down: true,
            },
            KeyboardEvent {
                key_code: KEY_CODE_OPTION,
                flags: DICTATION_HOLD_SHORTCUT.flags,
                key_down: true,
            },
            KeyboardEvent {
                key_code: DICTATION_HOLD_SHORTCUT.key_code,
                flags: DICTATION_HOLD_SHORTCUT.flags,
                key_down: true,
            },
        ]
    } else {
        [
            KeyboardEvent {
                key_code: DICTATION_HOLD_SHORTCUT.key_code,
                flags: DICTATION_HOLD_SHORTCUT.flags,
                key_down: false,
            },
            KeyboardEvent {
                key_code: KEY_CODE_OPTION,
                flags: COMMAND_FLAG | CONTROL_FLAG,
                key_down: false,
            },
            KeyboardEvent {
                key_code: KEY_CODE_CONTROL,
                flags: COMMAND_FLAG,
                key_down: false,
            },
            KeyboardEvent {
                key_code: KEY_CODE_COMMAND,
                flags: 0,
                key_down: false,
            },
        ]
    }
}

fn post_all_keyboard_events(
    events: impl IntoIterator<Item = KeyboardEvent>,
    mut post_event: impl FnMut(KeyboardEvent) -> io::Result<()>,
) -> io::Result<()> {
    let mut first_error: Option<io::Error> = None;
    for event in events {
        if let Err(error) = post_event(event)
            && first_error.is_none()
        {
            first_error = Some(error);
        }
    }

    first_error.map_or(Ok(()), Err)
}

fn post_shortcut_event(shortcut: KeyboardShortcut, key_down: bool) -> io::Result<()> {
    post_keyboard_event(KeyboardEvent {
        key_code: shortcut.key_code,
        flags: shortcut.flags,
        key_down,
    })
}

fn post_scroll_event(vertical_delta: i32) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        require_accessibility_trust()?;

        // SAFETY: Core Graphics owns the returned event. The code checks for null, posts the
        // event, and balances the create call with CFRelease.
        unsafe {
            let event = CGEventCreateScrollWheelEvent(
                std::ptr::null(),
                PIXEL_SCROLL_EVENT_UNIT,
                1,
                vertical_delta,
            );
            if event.is_null() {
                return Err(io::Error::other(
                    "Core Graphics could not create a scroll event",
                ));
            }
            CGEventPost(HID_EVENT_TAP, event);
            CFRelease(event);
        }
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = vertical_delta;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "scroll injection is implemented only for macOS",
        ))
    }
}

fn post_keyboard_event(keyboard_event: KeyboardEvent) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        require_accessibility_trust()?;

        // SAFETY: Core Graphics owns the returned event. The code checks for null, posts the
        // event, and balances the create call with CFRelease.
        unsafe {
            let event = CGEventCreateKeyboardEvent(
                std::ptr::null(),
                keyboard_event.key_code,
                keyboard_event.key_down,
            );
            if event.is_null() {
                return Err(io::Error::other(
                    "Core Graphics could not create a key event",
                ));
            }
            CGEventSetFlags(event, keyboard_event.flags);
            CGEventPost(HID_EVENT_TAP, event);
            CFRelease(event);
        }
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = keyboard_event;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "keyboard injection is implemented only for macOS",
        ))
    }
}

#[cfg(target_os = "macos")]
fn require_accessibility_trust() -> io::Result<()> {
    if accessibility_is_trusted() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "macOS Accessibility access is required to post keyboard and scroll events",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::{
        COMMAND_FLAG, CONTROL_FLAG, DICTATION_HOLD_SHORTCUT, KEY_CODE_COMMAND, KEY_CODE_CONTROL,
        KEY_CODE_OPTION, KeyboardEvent, MacOsEventSink, OPTION_FLAG, dictation_keyboard_events,
    };

    #[test]
    fn emits_complete_dictation_press_and_release_sequences() {
        assert_eq!(
            dictation_keyboard_events(true),
            [
                KeyboardEvent {
                    key_code: KEY_CODE_COMMAND,
                    flags: COMMAND_FLAG,
                    key_down: true,
                },
                KeyboardEvent {
                    key_code: KEY_CODE_CONTROL,
                    flags: COMMAND_FLAG | CONTROL_FLAG,
                    key_down: true,
                },
                KeyboardEvent {
                    key_code: KEY_CODE_OPTION,
                    flags: COMMAND_FLAG | CONTROL_FLAG | OPTION_FLAG,
                    key_down: true,
                },
                KeyboardEvent {
                    key_code: DICTATION_HOLD_SHORTCUT.key_code,
                    flags: DICTATION_HOLD_SHORTCUT.flags,
                    key_down: true,
                },
            ]
        );
        assert_eq!(
            dictation_keyboard_events(false),
            [
                KeyboardEvent {
                    key_code: DICTATION_HOLD_SHORTCUT.key_code,
                    flags: DICTATION_HOLD_SHORTCUT.flags,
                    key_down: false,
                },
                KeyboardEvent {
                    key_code: KEY_CODE_OPTION,
                    flags: COMMAND_FLAG | CONTROL_FLAG,
                    key_down: false,
                },
                KeyboardEvent {
                    key_code: KEY_CODE_CONTROL,
                    flags: COMMAND_FLAG,
                    key_down: false,
                },
                KeyboardEvent {
                    key_code: KEY_CODE_COMMAND,
                    flags: 0,
                    key_down: false,
                },
            ]
        );
    }

    #[test]
    fn unwinds_a_partially_posted_dictation_press() {
        let mut sink = MacOsEventSink::default();
        let mut event_count = 0;
        let mut posted_events = Vec::new();

        let result = sink.transition_dictation_hold_with(true, |event| {
            event_count += 1;
            if event_count == 3 {
                Err(io::Error::other("simulated press failure"))
            } else {
                posted_events.push(event);
                Ok(())
            }
        });

        assert!(result.is_err());
        assert!(!sink.dictation_hold_active);
        assert_eq!(posted_events.len(), 6);
        assert!(posted_events[2..].iter().all(|event| !event.key_down));
    }

    #[test]
    fn retains_uncertain_hold_state_until_release_can_be_retried() {
        let mut sink = MacOsEventSink::default();
        sink.transition_dictation_hold_with(true, |_| Ok(()))
            .expect("dictation press");

        let mut failed_once = false;
        let release_result = sink.transition_dictation_hold_with(false, |_| {
            if failed_once {
                Ok(())
            } else {
                failed_once = true;
                Err(io::Error::other("simulated release failure"))
            }
        });
        assert!(release_result.is_err());
        assert!(sink.dictation_hold_active);

        sink.transition_dictation_hold_with(false, |_| Ok(()))
            .expect("retried release");
        assert!(!sink.dictation_hold_active);
    }
}
