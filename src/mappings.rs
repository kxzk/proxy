use std::time::{Duration, Instant};

use crate::controller::{ButtonSet, ControllerButton, ControllerReport, DpadDirection};

const TRIGGER_PRESS_THRESHOLD: u8 = 0x20;
const TRIGGER_RELEASE_THRESHOLD: u8 = 0x08;
const STICK_UP_THRESHOLD: u8 = 0x40;
const STICK_DOWN_THRESHOLD: u8 = 0xbe;
const PINNED_TASK_INITIAL_REPEAT_DELAY: Duration = Duration::from_millis(450);
const PINNED_TASK_REPEAT_INTERVAL: Duration = Duration::from_millis(350);
const CONVERSATION_SCROLL_INITIAL_REPEAT_DELAY: Duration = Duration::from_millis(80);
const CONVERSATION_SCROLL_REPEAT_INTERVAL: Duration = Duration::from_millis(40);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TriggerAction {
    BringCodexToFront,
    ToggleRealtimeVoice,
    EndRealtimeVoice,
    SubmitMessage,
    NewTask,
    NewStandaloneTask,
    OpenPinnedTask,
    PinCurrentTask,
    UnpinCurrentTask,
    OpenChrome,
    ClearComposerText,
    OpenSlack,
    PreviousPinnedTask,
    NextPinnedTask,
    ScrollConversationUp,
    ScrollConversationDown,
    PreviousProject,
    NextProject,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionEvent {
    Trigger {
        input_label: &'static str,
        action: TriggerAction,
    },
    DictationHoldChanged {
        input_label: &'static str,
        is_pressed: bool,
    },
}

impl ActionEvent {
    #[must_use]
    pub const fn input_label(self) -> &'static str {
        match self {
            Self::Trigger { input_label, .. } | Self::DictationHoldChanged { input_label, .. } => {
                input_label
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ButtonBinding {
    button: ControllerButton,
    input_label: &'static str,
    action: TriggerAction,
}

const BUTTON_BINDINGS: [ButtonBinding; 11] = [
    ButtonBinding {
        button: ControllerButton::L4,
        input_label: "L4",
        action: TriggerAction::BringCodexToFront,
    },
    ButtonBinding {
        button: ControllerButton::A,
        input_label: "A",
        action: TriggerAction::SubmitMessage,
    },
    ButtonBinding {
        button: ControllerButton::L3,
        input_label: "L3",
        action: TriggerAction::OpenPinnedTask,
    },
    ButtonBinding {
        button: ControllerButton::X,
        input_label: "X",
        action: TriggerAction::NewTask,
    },
    ButtonBinding {
        button: ControllerButton::Y,
        input_label: "Y",
        action: TriggerAction::NewStandaloneTask,
    },
    ButtonBinding {
        button: ControllerButton::L1,
        input_label: "LB",
        action: TriggerAction::EndRealtimeVoice,
    },
    ButtonBinding {
        button: ControllerButton::R1,
        input_label: "RB",
        action: TriggerAction::OpenChrome,
    },
    ButtonBinding {
        button: ControllerButton::R3,
        input_label: "R3",
        action: TriggerAction::ClearComposerText,
    },
    ButtonBinding {
        button: ControllerButton::R4,
        input_label: "R4",
        action: TriggerAction::OpenSlack,
    },
    ButtonBinding {
        button: ControllerButton::Plus,
        input_label: "Plus",
        action: TriggerAction::PinCurrentTask,
    },
    ButtonBinding {
        button: ControllerButton::Minus,
        input_label: "Minus",
        action: TriggerAction::UnpinCurrentTask,
    },
];

#[derive(Clone, Copy)]
struct DirectionalBinding {
    up_action: TriggerAction,
    up_label: &'static str,
    down_action: TriggerAction,
    down_label: &'static str,
}

const PINNED_TASK_BINDING: DirectionalBinding = DirectionalBinding {
    up_action: TriggerAction::PreviousPinnedTask,
    up_label: "Left stick up",
    down_action: TriggerAction::NextPinnedTask,
    down_label: "Left stick down",
};
const CONVERSATION_SCROLL_BINDING: DirectionalBinding = DirectionalBinding {
    up_action: TriggerAction::ScrollConversationUp,
    up_label: "Right stick up",
    down_action: TriggerAction::ScrollConversationDown,
    down_label: "Right stick down",
};
const PROJECT_BINDING: DirectionalBinding = DirectionalBinding {
    up_action: TriggerAction::PreviousProject,
    up_label: "D-pad up",
    down_action: TriggerAction::NextProject,
    down_label: "D-pad down",
};

impl DirectionalBinding {
    const fn event(self, direction: VerticalDirection) -> Option<ActionEvent> {
        match direction {
            VerticalDirection::Up => Some(ActionEvent::Trigger {
                input_label: self.up_label,
                action: self.up_action,
            }),
            VerticalDirection::Down => Some(ActionEvent::Trigger {
                input_label: self.down_label,
                action: self.down_action,
            }),
            VerticalDirection::Neutral => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum VerticalDirection {
    Up,
    Down,
    #[default]
    Neutral,
}

impl VerticalDirection {
    const fn from_y_axis(y_axis: u8) -> Self {
        if y_axis <= STICK_UP_THRESHOLD {
            Self::Up
        } else if y_axis >= STICK_DOWN_THRESHOLD {
            Self::Down
        } else {
            Self::Neutral
        }
    }

    const fn from_dpad(dpad: DpadDirection) -> Self {
        match dpad {
            DpadDirection::Up => Self::Up,
            DpadDirection::Down => Self::Down,
            _ => Self::Neutral,
        }
    }
}

#[derive(Debug, Default)]
struct RepeatingVerticalInput {
    direction: VerticalDirection,
    next_repeat_at: Option<Instant>,
}

impl RepeatingVerticalInput {
    fn update(
        &mut self,
        y_axis: u8,
        now: Instant,
        initial_repeat_delay: Duration,
        binding: DirectionalBinding,
        events: &mut Vec<ActionEvent>,
    ) {
        let direction: VerticalDirection = VerticalDirection::from_y_axis(y_axis);
        if direction == self.direction {
            return;
        }

        self.direction = direction;
        let Some(event) = binding.event(direction) else {
            self.next_repeat_at = None;
            return;
        };

        events.push(event);
        self.next_repeat_at = Some(now + initial_repeat_delay);
    }

    fn push_repeat(
        &mut self,
        now: Instant,
        repeat_interval: Duration,
        binding: DirectionalBinding,
        events: &mut Vec<ActionEvent>,
    ) {
        let Some(repeat_at) = self.next_repeat_at else {
            return;
        };

        if now < repeat_at {
            return;
        }

        let Some(event) = binding.event(self.direction) else {
            self.next_repeat_at = None;
            return;
        };

        let mut next_repeat_at: Instant = repeat_at + repeat_interval;
        while next_repeat_at <= now {
            next_repeat_at += repeat_interval;
        }
        self.next_repeat_at = Some(next_repeat_at);
        events.push(event);
    }
}

#[derive(Debug, Default)]
pub struct InputMapper {
    previous_buttons: ButtonSet,
    left_trigger_active: bool,
    dpad_direction: VerticalDirection,
    left_stick: RepeatingVerticalInput,
    right_stick: RepeatingVerticalInput,
}

impl InputMapper {
    pub fn update(&mut self, report: &ControllerReport, now: Instant) -> Vec<ActionEvent> {
        let current_buttons: ButtonSet = report.pressed_buttons();
        let pressed_buttons: ButtonSet = current_buttons.pressed_since(self.previous_buttons);
        let mut events: Vec<ActionEvent> = Vec::new();

        for binding in BUTTON_BINDINGS {
            if pressed_buttons.contains(binding.button) {
                events.push(ActionEvent::Trigger {
                    input_label: binding.input_label,
                    action: binding.action,
                });
            }
        }

        self.update_left_trigger(report, &mut events);
        push_dictation_edge(
            &mut events,
            self.previous_buttons.contains(ControllerButton::B),
            current_buttons.contains(ControllerButton::B),
        );
        self.update_dpad(report.dpad, &mut events);
        self.left_stick.update(
            report.left_stick.y,
            now,
            PINNED_TASK_INITIAL_REPEAT_DELAY,
            PINNED_TASK_BINDING,
            &mut events,
        );
        self.right_stick.update(
            report.right_stick.y,
            now,
            CONVERSATION_SCROLL_INITIAL_REPEAT_DELAY,
            CONVERSATION_SCROLL_BINDING,
            &mut events,
        );
        self.previous_buttons = current_buttons;

        events
    }

    pub fn tick(&mut self, now: Instant) -> Vec<ActionEvent> {
        let mut events: Vec<ActionEvent> = Vec::new();
        self.left_stick.push_repeat(
            now,
            PINNED_TASK_REPEAT_INTERVAL,
            PINNED_TASK_BINDING,
            &mut events,
        );
        self.right_stick.push_repeat(
            now,
            CONVERSATION_SCROLL_REPEAT_INTERVAL,
            CONVERSATION_SCROLL_BINDING,
            &mut events,
        );
        events
    }

    fn update_left_trigger(&mut self, report: &ControllerReport, events: &mut Vec<ActionEvent>) {
        let digital_flag: bool = report.is_pressed(ControllerButton::LeftTrigger);
        if !self.left_trigger_active
            && (digital_flag || report.left_trigger >= TRIGGER_PRESS_THRESHOLD)
        {
            self.left_trigger_active = true;
            events.push(ActionEvent::Trigger {
                input_label: "LT",
                action: TriggerAction::ToggleRealtimeVoice,
            });
        } else if self.left_trigger_active
            && !digital_flag
            && report.left_trigger <= TRIGGER_RELEASE_THRESHOLD
        {
            self.left_trigger_active = false;
        }
    }

    fn update_dpad(&mut self, dpad: DpadDirection, events: &mut Vec<ActionEvent>) {
        let direction: VerticalDirection = VerticalDirection::from_dpad(dpad);
        if direction == self.dpad_direction {
            return;
        }

        self.dpad_direction = direction;
        let Some(event) = PROJECT_BINDING.event(direction) else {
            return;
        };

        events.push(event);
    }
}

fn push_dictation_edge(events: &mut Vec<ActionEvent>, was_pressed: bool, is_pressed: bool) {
    if is_pressed != was_pressed {
        events.push(ActionEvent::DictationHoldChanged {
            input_label: "B",
            is_pressed,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::time::{Duration, Instant};

    use super::{ActionEvent, BUTTON_BINDINGS, InputMapper, TriggerAction};
    use crate::controller::ControllerReport;

    const IDLE_REPORT: [u8; 10] = [0x01, 0x00, 0x00, 0x0f, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00];

    fn parse_report(report: [u8; 10]) -> ControllerReport {
        ControllerReport::parse(&report).expect("valid report")
    }

    fn trigger(input_label: &'static str, action: TriggerAction) -> ActionEvent {
        ActionEvent::Trigger {
            input_label,
            action,
        }
    }

    fn dictation_hold(is_pressed: bool) -> ActionEvent {
        ActionEvent::DictationHoldChanged {
            input_label: "B",
            is_pressed,
        }
    }

    #[test]
    fn binding_table_has_unique_buttons_labels_and_actions() {
        assert_eq!(
            BUTTON_BINDINGS
                .iter()
                .map(|binding| binding.button)
                .collect::<HashSet<_>>()
                .len(),
            BUTTON_BINDINGS.len()
        );
        assert_eq!(
            BUTTON_BINDINGS
                .iter()
                .map(|binding| binding.input_label)
                .collect::<HashSet<_>>()
                .len(),
            BUTTON_BINDINGS.len()
        );
        assert_eq!(
            BUTTON_BINDINGS
                .iter()
                .map(|binding| binding.action)
                .collect::<HashSet<_>>()
                .len(),
            BUTTON_BINDINGS.len()
        );
    }

    #[test]
    fn maps_each_digital_button_on_its_press_edge() {
        let mappings: [(u8, u8, &'static str, TriggerAction); 11] = [
            (0x04, 0x00, "L4", TriggerAction::BringCodexToFront),
            (0x01, 0x00, "A", TriggerAction::SubmitMessage),
            (0x00, 0x20, "L3", TriggerAction::OpenPinnedTask),
            (0x08, 0x00, "X", TriggerAction::NewTask),
            (0x10, 0x00, "Y", TriggerAction::NewStandaloneTask),
            (0x40, 0x00, "LB", TriggerAction::EndRealtimeVoice),
            (0x80, 0x00, "RB", TriggerAction::OpenChrome),
            (0x00, 0x40, "R3", TriggerAction::ClearComposerText),
            (0x20, 0x00, "R4", TriggerAction::OpenSlack),
            (0x00, 0x08, "Plus", TriggerAction::PinCurrentTask),
            (0x00, 0x04, "Minus", TriggerAction::UnpinCurrentTask),
        ];

        for (buttons_low, buttons_high, input_label, expected_action) in mappings {
            let mut mapper: InputMapper = InputMapper::default();
            let now: Instant = Instant::now();
            let pressed: ControllerReport = parse_report([
                0x01,
                buttons_low,
                buttons_high,
                0x0f,
                0x7f,
                0x7f,
                0x7f,
                0x7f,
                0x00,
                0x00,
            ]);

            assert_eq!(
                mapper.update(&pressed, now),
                vec![trigger(input_label, expected_action)]
            );
            assert!(mapper.update(&pressed, now).is_empty());
            assert!(mapper.update(&parse_report(IDLE_REPORT), now).is_empty());
            assert_eq!(
                mapper.update(&pressed, now),
                vec![trigger(input_label, expected_action)]
            );
        }
    }

    #[test]
    fn holds_dictation_until_the_b_button_is_released() {
        let mut mapper: InputMapper = InputMapper::default();
        let now: Instant = Instant::now();
        let pressed: ControllerReport =
            parse_report([0x01, 0x02, 0x00, 0x0f, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00]);

        assert_eq!(mapper.update(&pressed, now), vec![dictation_hold(true)]);
        assert!(mapper.update(&pressed, now).is_empty());
        assert_eq!(
            mapper.update(&parse_report(IDLE_REPORT), now),
            vec![dictation_hold(false)]
        );
    }

    #[test]
    fn leaves_the_right_trigger_unmapped() {
        let mut mapper: InputMapper = InputMapper::default();
        let now: Instant = Instant::now();
        let right_trigger: ControllerReport =
            parse_report([0x01, 0x00, 0x02, 0x0f, 0x7f, 0x7f, 0x7f, 0x7f, 0xff, 0x00]);

        assert!(mapper.update(&right_trigger, now).is_empty());
        assert!(mapper.update(&parse_report(IDLE_REPORT), now).is_empty());
    }

    #[test]
    fn toggles_realtime_voice_once_per_left_trigger_press() {
        let mut mapper: InputMapper = InputMapper::default();
        let now: Instant = Instant::now();
        let pressed: ControllerReport =
            parse_report([0x01, 0x00, 0x01, 0x0f, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0xff]);

        assert_eq!(
            mapper.update(&pressed, now),
            vec![trigger("LT", TriggerAction::ToggleRealtimeVoice)]
        );
        assert!(mapper.update(&pressed, now).is_empty());
        assert!(mapper.update(&parse_report(IDLE_REPORT), now).is_empty());
        assert_eq!(
            mapper.update(&pressed, now),
            vec![trigger("LT", TriggerAction::ToggleRealtimeVoice)]
        );
    }

    #[test]
    fn repeats_pinned_task_navigation_after_the_initial_delay() {
        let mut mapper: InputMapper = InputMapper::default();
        let now: Instant = Instant::now();
        let stick_up: ControllerReport =
            parse_report([0x01, 0x00, 0x00, 0x0f, 0x7f, 0x00, 0x7f, 0x7f, 0x00, 0x00]);

        assert_eq!(
            mapper.update(&stick_up, now),
            vec![trigger("Left stick up", TriggerAction::PreviousPinnedTask)]
        );
        assert!(mapper.tick(now + Duration::from_millis(449)).is_empty());
        assert_eq!(
            mapper.tick(now + Duration::from_millis(450)),
            vec![trigger("Left stick up", TriggerAction::PreviousPinnedTask)]
        );
        assert!(mapper.tick(now + Duration::from_millis(799)).is_empty());
        assert_eq!(
            mapper.tick(now + Duration::from_millis(800)),
            vec![trigger("Left stick up", TriggerAction::PreviousPinnedTask)]
        );
        assert!(
            mapper
                .update(&parse_report(IDLE_REPORT), now + Duration::from_millis(801))
                .is_empty()
        );
        assert!(mapper.tick(now + Duration::from_secs(1)).is_empty());
    }

    #[test]
    fn changes_pinned_task_direction_without_waiting_for_repeat() {
        let mut mapper: InputMapper = InputMapper::default();
        let now: Instant = Instant::now();
        let stick_up: ControllerReport =
            parse_report([0x01, 0x00, 0x00, 0x0f, 0x7f, 0x00, 0x7f, 0x7f, 0x00, 0x00]);
        let stick_down: ControllerReport =
            parse_report([0x01, 0x00, 0x00, 0x0f, 0x7f, 0xff, 0x7f, 0x7f, 0x00, 0x00]);

        assert_eq!(
            mapper.update(&stick_up, now),
            vec![trigger("Left stick up", TriggerAction::PreviousPinnedTask)]
        );
        assert_eq!(
            mapper.update(&stick_down, now + Duration::from_millis(50)),
            vec![trigger("Left stick down", TriggerAction::NextPinnedTask)]
        );
    }

    #[test]
    fn repeats_conversation_scrolling_while_the_right_stick_is_held() {
        let mut mapper: InputMapper = InputMapper::default();
        let now: Instant = Instant::now();
        let stick_down: ControllerReport =
            parse_report([0x01, 0x00, 0x00, 0x0f, 0x7f, 0x7f, 0x7f, 0xff, 0x00, 0x00]);

        assert_eq!(
            mapper.update(&stick_down, now),
            vec![trigger(
                "Right stick down",
                TriggerAction::ScrollConversationDown
            )]
        );
        assert!(mapper.tick(now + Duration::from_millis(79)).is_empty());
        assert_eq!(
            mapper.tick(now + Duration::from_millis(80)),
            vec![trigger(
                "Right stick down",
                TriggerAction::ScrollConversationDown
            )]
        );
        assert!(mapper.tick(now + Duration::from_millis(119)).is_empty());
        assert_eq!(
            mapper.tick(now + Duration::from_millis(120)),
            vec![trigger(
                "Right stick down",
                TriggerAction::ScrollConversationDown
            )]
        );
    }

    #[test]
    fn maps_vertical_dpad_press_edges_to_project_navigation() {
        let mut mapper: InputMapper = InputMapper::default();
        let now: Instant = Instant::now();
        let dpad_up: ControllerReport =
            parse_report([0x01, 0x00, 0x00, 0x00, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00]);
        let dpad_down: ControllerReport =
            parse_report([0x01, 0x00, 0x00, 0x04, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00]);
        let dpad_diagonal: ControllerReport =
            parse_report([0x01, 0x00, 0x00, 0x01, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00]);

        assert_eq!(
            mapper.update(&dpad_up, now),
            vec![trigger("D-pad up", TriggerAction::PreviousProject)]
        );
        assert!(mapper.update(&dpad_up, now).is_empty());
        assert!(mapper.update(&dpad_diagonal, now).is_empty());
        assert_eq!(
            mapper.update(&dpad_down, now),
            vec![trigger("D-pad down", TriggerAction::NextProject)]
        );
    }

    #[test]
    fn emits_dictation_release_only_on_a_button_transition() {
        let mut mapper: InputMapper = InputMapper::default();
        let now: Instant = Instant::now();
        let pressed: ControllerReport =
            parse_report([0x01, 0x02, 0x00, 0x0f, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00]);

        assert_eq!(mapper.update(&pressed, now), vec![dictation_hold(true)]);
        assert_eq!(
            mapper.update(&parse_report(IDLE_REPORT), now),
            vec![dictation_hold(false)]
        );
        assert!(mapper.update(&parse_report(IDLE_REPORT), now).is_empty());
    }
}
