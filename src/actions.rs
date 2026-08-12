mod codex_state;
pub mod diagnostics;
mod macos;
mod navigation;
mod pending;

use std::collections::HashMap;
use std::io;
use std::time::{Duration, Instant};

use codex_state::{CodexStateStore, ProjectId, TaskId, TaskRecord};
use macos::{
    CHROME_BUNDLE_IDENTIFIER, CODEX_BUNDLE_IDENTIFIER, DELETE_SHORTCUT,
    END_REALTIME_VOICE_SHORTCUT, MacOsEventSink, NEW_STANDALONE_TASK_SHORTCUT, NEW_TASK_SHORTCUT,
    REALTIME_VOICE_SHORTCUT, SELECT_ALL_SHORTCUT, SLACK_BUNDLE_IDENTIFIER, SUBMIT_MESSAGE_SHORTCUT,
    TOGGLE_PIN_SHORTCUT,
};
use navigation::{
    SequenceDirection, adjacent_pinned_task, adjacent_project_task, most_recent_pinned_task,
};
use pending::{PendingValue, effective_optional_value};

use crate::mappings::{ActionEvent, TriggerAction};

pub use macos::accessibility_is_trusted;

const FOCUS_DEADLINE: Duration = Duration::from_millis(1_500);
const STATE_PROPAGATION_WINDOW: Duration = Duration::from_secs(3);
const SCROLL_FOCUS_WINDOW: Duration = Duration::from_millis(500);
const CONVERSATION_SCROLL_DELTA_PIXELS: i32 = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PinStateChange {
    Changed,
    AlreadyInRequestedState,
}

trait CodexStateAccess {
    fn visible_tasks_by_recency(&mut self) -> io::Result<Vec<TaskRecord>>;
    fn global_state(&mut self) -> io::Result<codex_state::CodexGlobalState>;
}

impl CodexStateAccess for CodexStateStore {
    fn visible_tasks_by_recency(&mut self) -> io::Result<Vec<TaskRecord>> {
        Self::visible_tasks_by_recency(self)
    }

    fn global_state(&mut self) -> io::Result<codex_state::CodexGlobalState> {
        Self::global_state(self)
    }
}

trait PlatformEventSink {
    fn set_dictation_hold(&mut self, is_pressed: bool) -> io::Result<()>;
    fn release_active_inputs(&mut self) -> io::Result<()>;
    fn press_shortcut(&mut self, shortcut: macos::KeyboardShortcut) -> io::Result<()>;
    fn post_scroll(&mut self, vertical_delta: i32) -> io::Result<()>;
    fn open_bundle(&mut self, bundle_identifier: &str) -> io::Result<()>;
    fn spawn_bundle(&mut self, bundle_identifier: &str) -> io::Result<()>;
    fn spawn_url(&mut self, url: &str) -> io::Result<()>;
    fn frontmost_bundle_id(&self) -> Option<String>;
    fn wait_for_frontmost(&self, bundle_identifier: &str, deadline: Duration) -> io::Result<()>;
    fn reap_open_processes(&mut self) -> Vec<io::Error>;
}

impl PlatformEventSink for MacOsEventSink {
    fn set_dictation_hold(&mut self, is_pressed: bool) -> io::Result<()> {
        Self::set_dictation_hold(self, is_pressed)
    }

    fn release_active_inputs(&mut self) -> io::Result<()> {
        Self::release_active_inputs(self)
    }

    fn press_shortcut(&mut self, shortcut: macos::KeyboardShortcut) -> io::Result<()> {
        Self::press_shortcut(self, shortcut)
    }

    fn post_scroll(&mut self, vertical_delta: i32) -> io::Result<()> {
        Self::post_scroll(self, vertical_delta)
    }

    fn open_bundle(&mut self, bundle_identifier: &str) -> io::Result<()> {
        Self::open_bundle(self, bundle_identifier)
    }

    fn spawn_bundle(&mut self, bundle_identifier: &str) -> io::Result<()> {
        Self::spawn_bundle(self, bundle_identifier)
    }

    fn spawn_url(&mut self, url: &str) -> io::Result<()> {
        Self::spawn_url(self, url)
    }

    fn frontmost_bundle_id(&self) -> Option<String> {
        Self::frontmost_bundle_id(self)
    }

    fn wait_for_frontmost(&self, bundle_identifier: &str, deadline: Duration) -> io::Result<()> {
        Self::wait_for_frontmost(self, bundle_identifier, deadline)
    }

    fn reap_open_processes(&mut self) -> Vec<io::Error> {
        Self::reap_open_processes(self)
    }
}

pub struct ActionExecutor {
    codex_state: Box<dyn CodexStateAccess>,
    macos_events: Box<dyn PlatformEventSink>,
    pin_state_overrides: HashMap<TaskId, PendingValue<bool>>,
    project_selection_override: Option<PendingValue<ProjectId>>,
    task_selection_override: Option<PendingValue<TaskId>>,
    last_conversation_scroll_at: Option<Instant>,
}

impl ActionExecutor {
    /// Opens the local Codex state boundaries used to execute controller actions.
    ///
    /// # Errors
    ///
    /// Returns an error when Codex state discovery or validation fails.
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            codex_state: Box::new(CodexStateStore::discover()?),
            macos_events: Box::new(MacOsEventSink::default()),
            pin_state_overrides: HashMap::new(),
            project_selection_override: None,
            task_selection_override: None,
            last_conversation_scroll_at: None,
        })
    }

    /// Executes one mapped controller action.
    ///
    /// # Errors
    ///
    /// Returns an error when required state, activation, or platform event work fails.
    pub fn execute(&mut self, event: ActionEvent) -> io::Result<&'static str> {
        self.execute_at(event, Instant::now())
    }

    /// Reaps completed fire-and-forget application opens and returns deferred failures.
    pub fn reap_background_processes(&mut self) -> Vec<io::Error> {
        self.macos_events.reap_open_processes()
    }

    fn execute_at(&mut self, event: ActionEvent, now: Instant) -> io::Result<&'static str> {
        match event {
            ActionEvent::Trigger { action, .. } => self.execute_trigger(action, now),
            ActionEvent::DictationHoldChanged { is_pressed, .. } => {
                self.macos_events.set_dictation_hold(is_pressed)?;
                if is_pressed {
                    Ok("hold-to-dictate started")
                } else {
                    Ok("hold-to-dictate stopped")
                }
            }
        }
    }

    /// Releases any input that the daemon currently holds.
    ///
    /// # Errors
    ///
    /// Returns an error when the platform does not accept the release event.
    pub fn release_active_inputs(&mut self) -> io::Result<()> {
        self.macos_events.release_active_inputs()
    }

    fn execute_trigger(&mut self, action: TriggerAction, now: Instant) -> io::Result<&'static str> {
        match action {
            TriggerAction::BringCodexToFront => {
                self.activate_codex()?;
                Ok("Codex activated")
            }
            TriggerAction::ToggleRealtimeVoice => {
                self.macos_events.press_shortcut(REALTIME_VOICE_SHORTCUT)?;
                Ok("realtime voice toggled")
            }
            TriggerAction::EndRealtimeVoice => {
                self.activate_codex_and_press(END_REALTIME_VOICE_SHORTCUT)?;
                Ok("realtime voice call ended")
            }
            TriggerAction::SubmitMessage => {
                self.activate_codex_and_press(SUBMIT_MESSAGE_SHORTCUT)?;
                Ok("message submitted")
            }
            TriggerAction::NewTask => {
                self.activate_codex_and_press(NEW_TASK_SHORTCUT)?;
                Ok("new task opened")
            }
            TriggerAction::NewStandaloneTask => {
                self.activate_codex_and_press(NEW_STANDALONE_TASK_SHORTCUT)?;
                Ok("new standalone task opened")
            }
            TriggerAction::OpenPinnedTask => {
                self.open_most_recent_pinned_task(now)?;
                Ok("most recent pinned task opened")
            }
            TriggerAction::PinCurrentTask => match self.set_current_task_pinned(true, now)? {
                PinStateChange::Changed => Ok("current task pinned"),
                PinStateChange::AlreadyInRequestedState => Ok("current task was already pinned"),
            },
            TriggerAction::UnpinCurrentTask => match self.set_current_task_pinned(false, now)? {
                PinStateChange::Changed => Ok("current task unpinned"),
                PinStateChange::AlreadyInRequestedState => Ok("current task was already unpinned"),
            },
            TriggerAction::OpenChrome => {
                self.macos_events.spawn_bundle(CHROME_BUNDLE_IDENTIFIER)?;
                Ok("Chrome activation requested")
            }
            TriggerAction::ClearComposerText => {
                self.clear_composer_text()?;
                Ok("focused Codex text cleared")
            }
            TriggerAction::OpenSlack => {
                self.macos_events.spawn_bundle(SLACK_BUNDLE_IDENTIFIER)?;
                Ok("Slack activation requested")
            }
            TriggerAction::PreviousPinnedTask => {
                self.open_adjacent_pinned_task(SequenceDirection::Previous, now)?;
                Ok("previous pinned task requested")
            }
            TriggerAction::NextPinnedTask => {
                self.open_adjacent_pinned_task(SequenceDirection::Next, now)?;
                Ok("next pinned task requested")
            }
            TriggerAction::ScrollConversationUp => {
                self.scroll_conversation(CONVERSATION_SCROLL_DELTA_PIXELS, now)?;
                Ok("conversation scrolled up")
            }
            TriggerAction::ScrollConversationDown => {
                self.scroll_conversation(-CONVERSATION_SCROLL_DELTA_PIXELS, now)?;
                Ok("conversation scrolled down")
            }
            TriggerAction::PreviousProject => {
                self.open_adjacent_project(SequenceDirection::Previous, now)?;
                Ok("previous project requested")
            }
            TriggerAction::NextProject => {
                self.open_adjacent_project(SequenceDirection::Next, now)?;
                Ok("next project requested")
            }
        }
    }

    fn activate_codex_and_press(&mut self, shortcut: macos::KeyboardShortcut) -> io::Result<()> {
        self.activate_codex()?;
        self.macos_events.press_shortcut(shortcut)
    }

    fn clear_composer_text(&mut self) -> io::Result<()> {
        self.activate_codex()?;
        self.macos_events.press_shortcut(SELECT_ALL_SHORTCUT)?;
        self.macos_events.press_shortcut(DELETE_SHORTCUT)
    }

    fn activate_codex(&mut self) -> io::Result<()> {
        if self.macos_events.frontmost_bundle_id().as_deref() == Some(CODEX_BUNDLE_IDENTIFIER) {
            return Ok(());
        }

        self.macos_events.open_bundle(CODEX_BUNDLE_IDENTIFIER)?;
        self.macos_events
            .wait_for_frontmost(CODEX_BUNDLE_IDENTIFIER, FOCUS_DEADLINE)
    }

    fn open_most_recent_pinned_task(&mut self, now: Instant) -> io::Result<()> {
        let project_state = self.codex_state.global_state()?;
        let tasks_by_recency = self.codex_state.visible_tasks_by_recency()?;
        let pinned_task_ids = self.effective_pinned_task_ids(project_state.pinned_task_ids, now);
        let task_id = most_recent_pinned_task(&tasks_by_recency, &pinned_task_ids)
            .ok_or_else(|| io::Error::other("no pinned Codex task was found"))?;

        self.open_task(&task_id, now)
    }

    fn open_adjacent_pinned_task(
        &mut self,
        direction: SequenceDirection,
        now: Instant,
    ) -> io::Result<()> {
        let global_state = self.codex_state.global_state()?;
        let tasks_by_recency = self.codex_state.visible_tasks_by_recency()?;
        let pinned_task_ids = self.effective_pinned_task_ids(global_state.pinned_task_ids, now);
        let persisted_current_task_id = tasks_by_recency.first().map(|task| &task.id);
        let current_task_id = self.effective_current_task_id(persisted_current_task_id, now);
        let task_id = adjacent_pinned_task(
            &tasks_by_recency,
            &pinned_task_ids,
            current_task_id.as_ref(),
            direction,
        )
        .ok_or_else(|| io::Error::other("no pinned Codex task was found"))?;

        self.open_task(&task_id, now)
    }

    fn open_adjacent_project(
        &mut self,
        direction: SequenceDirection,
        now: Instant,
    ) -> io::Result<()> {
        let global_state = self.codex_state.global_state()?;
        let tasks_by_recency = self.codex_state.visible_tasks_by_recency()?;
        let current_project_id =
            self.effective_selected_project_id(global_state.selected_project_id.as_ref(), now);
        let target = adjacent_project_task(
            &tasks_by_recency,
            &global_state,
            current_project_id.as_ref(),
            direction,
        )
        .ok_or_else(|| io::Error::other("no Codex project with an existing task was found"))?;

        self.open_task(&target.task_id, now)?;
        self.project_selection_override = Some(PendingValue::new(
            target.project_id,
            now,
            STATE_PROPAGATION_WINDOW,
        ));
        Ok(())
    }

    fn open_task(&mut self, task_id: &TaskId, now: Instant) -> io::Result<()> {
        self.macos_events
            .spawn_url(&format!("codex://threads/{}", task_id.as_str()))?;
        self.task_selection_override = Some(PendingValue::new(
            task_id.clone(),
            now,
            STATE_PROPAGATION_WINDOW,
        ));
        Ok(())
    }

    fn effective_current_task_id(
        &mut self,
        persisted_task_id: Option<&TaskId>,
        now: Instant,
    ) -> Option<TaskId> {
        effective_optional_value(&mut self.task_selection_override, persisted_task_id, now)
    }

    fn effective_selected_project_id(
        &mut self,
        persisted_project_id: Option<&ProjectId>,
        now: Instant,
    ) -> Option<ProjectId> {
        effective_optional_value(
            &mut self.project_selection_override,
            persisted_project_id,
            now,
        )
    }

    fn scroll_conversation(&mut self, vertical_delta: i32, now: Instant) -> io::Result<()> {
        let should_focus_codex = self
            .last_conversation_scroll_at
            .is_none_or(|last_scroll_at| {
                now.saturating_duration_since(last_scroll_at) > SCROLL_FOCUS_WINDOW
            });
        if should_focus_codex {
            self.activate_codex()?;
        }

        self.macos_events.post_scroll(vertical_delta)?;
        self.last_conversation_scroll_at = Some(now);
        Ok(())
    }

    fn set_current_task_pinned(
        &mut self,
        should_be_pinned: bool,
        now: Instant,
    ) -> io::Result<PinStateChange> {
        let tasks_by_recency = self.codex_state.visible_tasks_by_recency()?;
        let persisted_current_task_id = tasks_by_recency.first().map(|task| &task.id);
        let Some(current_task_id) = self.effective_current_task_id(persisted_current_task_id, now)
        else {
            return Err(io::Error::other("no current Codex task was found"));
        };
        let current_task = find_task(&tasks_by_recency, &current_task_id)
            .ok_or_else(|| io::Error::other("current Codex task is not visible"))?;
        let is_pinned = self.effective_pin_state(&current_task.id, current_task.is_pinned, now);

        if is_pinned == should_be_pinned {
            return Ok(PinStateChange::AlreadyInRequestedState);
        }

        self.activate_codex_and_press(TOGGLE_PIN_SHORTCUT)?;
        self.pin_state_overrides.insert(
            current_task.id.clone(),
            PendingValue::new(should_be_pinned, now, STATE_PROPAGATION_WINDOW),
        );
        Ok(PinStateChange::Changed)
    }

    fn effective_pinned_task_ids(
        &mut self,
        mut pinned_task_ids: Vec<TaskId>,
        now: Instant,
    ) -> Vec<TaskId> {
        let overridden_task_ids: Vec<TaskId> = self.pin_state_overrides.keys().cloned().collect();

        for task_id in overridden_task_ids {
            let persisted_state = pinned_task_ids.contains(&task_id);
            if self.effective_pin_state(&task_id, persisted_state, now) {
                if !persisted_state {
                    pinned_task_ids.push(task_id);
                }
            } else if persisted_state {
                pinned_task_ids.retain(|pinned_task_id| pinned_task_id != &task_id);
            }
        }

        pinned_task_ids
    }

    fn effective_pin_state(
        &mut self,
        task_id: &TaskId,
        persisted_state: bool,
        now: Instant,
    ) -> bool {
        let Some(pending_state) = self.pin_state_overrides.get(task_id) else {
            return persisted_state;
        };

        if pending_state.is_settled(&persisted_state, now) {
            self.pin_state_overrides.remove(task_id);
            persisted_state
        } else {
            *pending_state.expected()
        }
    }
}

fn find_task<'a>(tasks: &'a [TaskRecord], task_id: &TaskId) -> Option<&'a TaskRecord> {
    tasks.iter().find(|task| &task.id == task_id)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::io;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use super::codex_state::{CodexGlobalState, TaskId, TaskRecord};
    use super::macos::{
        CHROME_BUNDLE_IDENTIFIER, CODEX_BUNDLE_IDENTIFIER, KeyboardShortcut,
        SUBMIT_MESSAGE_SHORTCUT, TOGGLE_PIN_SHORTCUT,
    };
    use super::{ActionExecutor, CodexStateAccess, FOCUS_DEADLINE, PlatformEventSink};
    use crate::mappings::{ActionEvent, TriggerAction};

    #[derive(Clone, Debug, Eq, PartialEq)]
    enum SinkCall {
        ReleaseActiveInputs,
        SetDictationHold(bool),
        PressShortcut(KeyboardShortcut),
        PostScroll(i32),
        OpenBundle(String),
        SpawnBundle(String),
        SpawnUrl(String),
        WaitForFrontmost(String, Duration),
    }

    struct FakeCodexState {
        tasks: Vec<TaskRecord>,
        global_state: CodexGlobalState,
    }

    impl CodexStateAccess for FakeCodexState {
        fn visible_tasks_by_recency(&mut self) -> io::Result<Vec<TaskRecord>> {
            Ok(self.tasks.clone())
        }

        fn global_state(&mut self) -> io::Result<CodexGlobalState> {
            Ok(self.global_state.clone())
        }
    }

    struct FakePlatformEventSink {
        calls: Rc<RefCell<Vec<SinkCall>>>,
        frontmost_bundle_id: Option<String>,
        shortcut_error_kind: Option<io::ErrorKind>,
    }

    impl PlatformEventSink for FakePlatformEventSink {
        fn set_dictation_hold(&mut self, is_pressed: bool) -> io::Result<()> {
            self.calls
                .borrow_mut()
                .push(SinkCall::SetDictationHold(is_pressed));
            Ok(())
        }

        fn release_active_inputs(&mut self) -> io::Result<()> {
            self.calls.borrow_mut().push(SinkCall::ReleaseActiveInputs);
            Ok(())
        }

        fn press_shortcut(&mut self, shortcut: KeyboardShortcut) -> io::Result<()> {
            self.calls
                .borrow_mut()
                .push(SinkCall::PressShortcut(shortcut));
            self.shortcut_error_kind.map_or(Ok(()), |error_kind| {
                Err(io::Error::new(
                    error_kind,
                    "simulated platform event failure",
                ))
            })
        }

        fn post_scroll(&mut self, vertical_delta: i32) -> io::Result<()> {
            self.calls
                .borrow_mut()
                .push(SinkCall::PostScroll(vertical_delta));
            Ok(())
        }

        fn open_bundle(&mut self, bundle_identifier: &str) -> io::Result<()> {
            self.calls
                .borrow_mut()
                .push(SinkCall::OpenBundle(bundle_identifier.to_owned()));
            Ok(())
        }

        fn spawn_bundle(&mut self, bundle_identifier: &str) -> io::Result<()> {
            self.calls
                .borrow_mut()
                .push(SinkCall::SpawnBundle(bundle_identifier.to_owned()));
            Ok(())
        }

        fn spawn_url(&mut self, url: &str) -> io::Result<()> {
            self.calls
                .borrow_mut()
                .push(SinkCall::SpawnUrl(url.to_owned()));
            Ok(())
        }

        fn frontmost_bundle_id(&self) -> Option<String> {
            self.frontmost_bundle_id.clone()
        }

        fn wait_for_frontmost(
            &self,
            bundle_identifier: &str,
            deadline: Duration,
        ) -> io::Result<()> {
            self.calls.borrow_mut().push(SinkCall::WaitForFrontmost(
                bundle_identifier.to_owned(),
                deadline,
            ));
            Ok(())
        }

        fn reap_open_processes(&mut self) -> Vec<io::Error> {
            Vec::new()
        }
    }

    fn action_executor(
        tasks: Vec<TaskRecord>,
        frontmost_bundle_id: Option<&str>,
        shortcut_error_kind: Option<io::ErrorKind>,
    ) -> (ActionExecutor, Rc<RefCell<Vec<SinkCall>>>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let codex_state = FakeCodexState {
            tasks,
            global_state: CodexGlobalState {
                pinned_task_ids: Vec::new(),
                selected_project_id: None,
                ordered_project_ids: Vec::new(),
                task_project_ids: HashMap::new(),
            },
        };
        let platform_events = FakePlatformEventSink {
            calls: Rc::clone(&calls),
            frontmost_bundle_id: frontmost_bundle_id.map(str::to_owned),
            shortcut_error_kind,
        };
        let executor = ActionExecutor {
            codex_state: Box::new(codex_state),
            macos_events: Box::new(platform_events),
            pin_state_overrides: HashMap::new(),
            project_selection_override: None,
            task_selection_override: None,
            last_conversation_scroll_at: None,
        };
        (executor, calls)
    }

    fn trigger(action: TriggerAction) -> ActionEvent {
        ActionEvent::Trigger {
            input_label: "test input",
            action,
        }
    }

    #[test]
    fn pin_current_task_uses_the_platform_sink() {
        let task_id: TaskId = "00000000-0000-0000-0000-000000000001"
            .to_owned()
            .try_into()
            .expect("task ID");
        let (mut executor, calls) = action_executor(
            vec![TaskRecord {
                id: task_id,
                is_pinned: false,
            }],
            Some(CODEX_BUNDLE_IDENTIFIER),
            None,
        );

        let outcome = executor
            .execute_at(trigger(TriggerAction::PinCurrentTask), Instant::now())
            .expect("pin current task");

        assert_eq!(outcome, "current task pinned");
        assert_eq!(
            *calls.borrow(),
            vec![SinkCall::PressShortcut(TOGGLE_PIN_SHORTCUT)]
        );
    }

    #[test]
    fn open_chrome_spawns_without_waiting_for_focus() {
        let (mut executor, calls) = action_executor(Vec::new(), None, None);

        let outcome = executor
            .execute_at(trigger(TriggerAction::OpenChrome), Instant::now())
            .expect("open Chrome");

        assert_eq!(outcome, "Chrome activation requested");
        assert_eq!(
            *calls.borrow(),
            vec![SinkCall::SpawnBundle(CHROME_BUNDLE_IDENTIFIER.to_owned())]
        );
    }

    #[test]
    fn submit_skips_activation_when_codex_is_frontmost() {
        let (mut executor, calls) =
            action_executor(Vec::new(), Some(CODEX_BUNDLE_IDENTIFIER), None);

        executor
            .execute_at(trigger(TriggerAction::SubmitMessage), Instant::now())
            .expect("submit message");

        assert_eq!(
            *calls.borrow(),
            vec![SinkCall::PressShortcut(SUBMIT_MESSAGE_SHORTCUT)]
        );
    }

    #[test]
    fn submit_waits_for_codex_focus_before_posting_the_shortcut() {
        let (mut executor, calls) = action_executor(Vec::new(), Some("com.apple.finder"), None);

        executor
            .execute_at(trigger(TriggerAction::SubmitMessage), Instant::now())
            .expect("submit message");

        assert_eq!(
            *calls.borrow(),
            vec![
                SinkCall::OpenBundle(CODEX_BUNDLE_IDENTIFIER.to_owned()),
                SinkCall::WaitForFrontmost(CODEX_BUNDLE_IDENTIFIER.to_owned(), FOCUS_DEADLINE),
                SinkCall::PressShortcut(SUBMIT_MESSAGE_SHORTCUT),
            ]
        );
    }

    #[test]
    fn task_navigation_spawns_the_url_without_waiting() {
        let task_id: TaskId = "00000000-0000-0000-0000-000000000001"
            .to_owned()
            .try_into()
            .expect("task ID");
        let (mut executor, calls) = action_executor(Vec::new(), None, None);

        executor
            .open_task(&task_id, Instant::now())
            .expect("open task");

        assert_eq!(
            *calls.borrow(),
            vec![SinkCall::SpawnUrl(
                "codex://threads/00000000-0000-0000-0000-000000000001".to_owned()
            )]
        );
    }

    #[test]
    fn scroll_focus_window_avoids_repeated_activation() {
        let (mut executor, calls) = action_executor(Vec::new(), None, None);
        let now = Instant::now();

        executor
            .execute_at(trigger(TriggerAction::ScrollConversationDown), now)
            .expect("first scroll");
        executor
            .execute_at(
                trigger(TriggerAction::ScrollConversationDown),
                now + Duration::from_millis(100),
            )
            .expect("second scroll");
        executor
            .execute_at(
                trigger(TriggerAction::ScrollConversationDown),
                now + Duration::from_millis(601),
            )
            .expect("third scroll");

        let calls = calls.borrow();
        assert_eq!(
            calls
                .iter()
                .filter(|call| matches!(call, SinkCall::OpenBundle(_)))
                .count(),
            2
        );
        assert_eq!(
            calls
                .iter()
                .filter(|call| matches!(call, SinkCall::PostScroll(_)))
                .count(),
            3
        );
    }

    #[test]
    fn accessibility_failure_is_returned_by_the_action() {
        let (mut executor, _) = action_executor(
            Vec::new(),
            Some(CODEX_BUNDLE_IDENTIFIER),
            Some(io::ErrorKind::PermissionDenied),
        );

        let error = executor
            .execute_at(trigger(TriggerAction::SubmitMessage), Instant::now())
            .expect_err("untrusted event must fail");

        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }
}
