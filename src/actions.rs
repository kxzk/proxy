mod codex_state;
mod macos;
mod navigation;
mod pending;

use std::collections::HashMap;
use std::io;
use std::thread;
use std::time::{Duration, Instant};

use codex_state::{CodexStateStore, ProjectId, TaskId, TaskRecord};
use macos::{
    CHROME_BUNDLE_IDENTIFIER, CODEX_BUNDLE_IDENTIFIER, DELETE_SHORTCUT,
    END_REALTIME_VOICE_SHORTCUT, MacOsEventSink, NEW_STANDALONE_TASK_SHORTCUT, NEW_TASK_SHORTCUT,
    REALTIME_VOICE_SHORTCUT, SELECT_ALL_SHORTCUT, SLACK_BUNDLE_IDENTIFIER, SUBMIT_MESSAGE_SHORTCUT,
    TOGGLE_PIN_SHORTCUT, open_bundle, open_url,
};
use navigation::{
    SequenceDirection, adjacent_pinned_task, adjacent_project_task, most_recent_pinned_task,
};
use pending::{PendingValue, effective_optional_value};

use crate::mappings::{ActionEvent, TriggerAction};

pub use macos::accessibility_is_trusted;

const FOCUS_SETTLE_DELAY: Duration = Duration::from_millis(80);
const STATE_PROPAGATION_WINDOW: Duration = Duration::from_secs(3);
const SCROLL_FOCUS_WINDOW: Duration = Duration::from_millis(500);
const CONVERSATION_SCROLL_DELTA_PIXELS: i32 = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PinStateChange {
    Changed,
    AlreadyInRequestedState,
}

pub struct ActionExecutor {
    codex_state: CodexStateStore,
    macos_events: MacOsEventSink,
    pin_state_overrides: HashMap<TaskId, PendingValue<bool>>,
    project_selection_override: Option<PendingValue<ProjectId>>,
    task_selection_override: Option<PendingValue<TaskId>>,
    last_conversation_scroll_at: Option<Instant>,
}

impl ActionExecutor {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            codex_state: CodexStateStore::discover()?,
            macos_events: MacOsEventSink::default(),
            pin_state_overrides: HashMap::new(),
            project_selection_override: None,
            task_selection_override: None,
            last_conversation_scroll_at: None,
        })
    }

    pub fn execute(&mut self, event: ActionEvent) -> io::Result<&'static str> {
        let now = Instant::now();
        match event {
            ActionEvent::Trigger(action) => self.execute_trigger(action, now),
            ActionEvent::DictationHoldChanged { is_pressed } => {
                self.macos_events.set_dictation_hold(is_pressed)?;
                if is_pressed {
                    Ok("B pressed: hold-to-dictate started")
                } else {
                    Ok("B released: hold-to-dictate stopped")
                }
            }
        }
    }

    pub fn release_active_inputs(&mut self) -> io::Result<()> {
        self.macos_events.release_active_inputs()
    }

    fn execute_trigger(&mut self, action: TriggerAction, now: Instant) -> io::Result<&'static str> {
        match action {
            TriggerAction::BringCodexToFront => {
                self.activate_codex()?;
                Ok("L4 pressed: Codex activated")
            }
            TriggerAction::ToggleRealtimeVoice => {
                self.macos_events.press_shortcut(REALTIME_VOICE_SHORTCUT)?;
                Ok("LT pressed: realtime voice toggled")
            }
            TriggerAction::EndRealtimeVoice => {
                self.activate_codex_and_press(END_REALTIME_VOICE_SHORTCUT)?;
                Ok("LB pressed: realtime voice call ended")
            }
            TriggerAction::SubmitMessage => {
                self.activate_codex_and_press(SUBMIT_MESSAGE_SHORTCUT)?;
                Ok("A pressed: message submitted")
            }
            TriggerAction::NewTask => {
                self.activate_codex_and_press(NEW_TASK_SHORTCUT)?;
                Ok("X pressed: new task opened")
            }
            TriggerAction::NewStandaloneTask => {
                self.activate_codex_and_press(NEW_STANDALONE_TASK_SHORTCUT)?;
                Ok("Y pressed: new standalone task opened")
            }
            TriggerAction::OpenPinnedTask => {
                self.open_most_recent_pinned_task(now)?;
                Ok("L3 pressed: most recent pinned task opened")
            }
            TriggerAction::PinCurrentTask => match self.set_current_task_pinned(true, now)? {
                PinStateChange::Changed => Ok("Plus pressed: current task pinned"),
                PinStateChange::AlreadyInRequestedState => {
                    Ok("Plus pressed: current task was already pinned")
                }
            },
            TriggerAction::UnpinCurrentTask => match self.set_current_task_pinned(false, now)? {
                PinStateChange::Changed => Ok("Minus pressed: current task unpinned"),
                PinStateChange::AlreadyInRequestedState => {
                    Ok("Minus pressed: current task was already unpinned")
                }
            },
            TriggerAction::OpenChrome => {
                open_bundle(CHROME_BUNDLE_IDENTIFIER)?;
                Ok("RB pressed: Chrome activated")
            }
            TriggerAction::ClearComposerText => {
                self.clear_composer_text()?;
                Ok("right stick pressed: focused Codex text cleared")
            }
            TriggerAction::OpenSlack => {
                open_bundle(SLACK_BUNDLE_IDENTIFIER)?;
                Ok("R4 pressed: Slack activated")
            }
            TriggerAction::PreviousPinnedTask => {
                self.open_adjacent_pinned_task(SequenceDirection::Previous, now)?;
                Ok("left stick up: previous pinned task opened")
            }
            TriggerAction::NextPinnedTask => {
                self.open_adjacent_pinned_task(SequenceDirection::Next, now)?;
                Ok("left stick down: next pinned task opened")
            }
            TriggerAction::ScrollConversationUp => {
                self.scroll_conversation(CONVERSATION_SCROLL_DELTA_PIXELS, now)?;
                Ok("right stick up: conversation scrolled up")
            }
            TriggerAction::ScrollConversationDown => {
                self.scroll_conversation(-CONVERSATION_SCROLL_DELTA_PIXELS, now)?;
                Ok("right stick down: conversation scrolled down")
            }
            TriggerAction::PreviousProject => {
                self.open_adjacent_project(SequenceDirection::Previous, now)?;
                Ok("D-pad up: previous project opened")
            }
            TriggerAction::NextProject => {
                self.open_adjacent_project(SequenceDirection::Next, now)?;
                Ok("D-pad down: next project opened")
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
        open_bundle(CODEX_BUNDLE_IDENTIFIER)?;
        thread::sleep(FOCUS_SETTLE_DELAY);
        Ok(())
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
        open_url(&format!("codex://threads/{}", task_id.as_str()))?;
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
