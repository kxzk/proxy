use std::time::{Duration, Instant};

use crate::controller::{ControllerButton, ControllerReport, DpadDirection};

const TRIGGER_PRESS_THRESHOLD: u8 = 0x20;
const TRIGGER_RELEASE_THRESHOLD: u8 = 0x08;
const STICK_UP_THRESHOLD: u8 = 0x40;
const STICK_DOWN_THRESHOLD: u8 = 0xbe;
const PINNED_TASK_INITIAL_REPEAT_DELAY: Duration = Duration::from_millis(450);
const PINNED_TASK_REPEAT_INTERVAL: Duration = Duration::from_millis(350);
const CONVERSATION_SCROLL_INITIAL_REPEAT_DELAY: Duration = Duration::from_millis(80);
const CONVERSATION_SCROLL_REPEAT_INTERVAL: Duration = Duration::from_millis(40);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
    Trigger(TriggerAction),
    DictationHoldChanged { is_pressed: bool },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct MappedButtonState {
    a: bool,
    b: bool,
    x: bool,
    y: bool,
    l1: bool,
    r1: bool,
    l4: bool,
    r4: bool,
    l3: bool,
    r3: bool,
    minus: bool,
    plus: bool,
}

impl MappedButtonState {
    fn from_report(report: &ControllerReport) -> Self {
        Self {
            a: report.is_pressed(ControllerButton::A),
            b: report.is_pressed(ControllerButton::B),
            x: report.is_pressed(ControllerButton::X),
            y: report.is_pressed(ControllerButton::Y),
            l1: report.is_pressed(ControllerButton::L1),
            r1: report.is_pressed(ControllerButton::R1),
            l4: report.is_pressed(ControllerButton::L4),
            r4: report.is_pressed(ControllerButton::R4),
            l3: report.is_pressed(ControllerButton::L3),
            r3: report.is_pressed(ControllerButton::R3),
            minus: report.is_pressed(ControllerButton::Minus),
            plus: report.is_pressed(ControllerButton::Plus),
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
    fn from_y_axis(y_axis: u8) -> Self {
        if y_axis <= STICK_UP_THRESHOLD {
            Self::Up
        } else if y_axis >= STICK_DOWN_THRESHOLD {
            Self::Down
        } else {
            Self::Neutral
        }
    }

    fn from_dpad(dpad: DpadDirection) -> Self {
        match dpad {
            DpadDirection::Up => Self::Up,
            DpadDirection::Down => Self::Down,
            _ => Self::Neutral,
        }
    }

    fn action(self, up_action: TriggerAction, down_action: TriggerAction) -> Option<TriggerAction> {
        match self {
            Self::Up => Some(up_action),
            Self::Down => Some(down_action),
            Self::Neutral => None,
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
        up_action: TriggerAction,
        down_action: TriggerAction,
        events: &mut Vec<ActionEvent>,
    ) {
        let direction: VerticalDirection = VerticalDirection::from_y_axis(y_axis);
        if direction == self.direction {
            return;
        }

        self.direction = direction;
        let Some(action) = direction.action(up_action, down_action) else {
            self.next_repeat_at = None;
            return;
        };

        events.push(ActionEvent::Trigger(action));
        self.next_repeat_at = Some(now + initial_repeat_delay);
    }

    fn push_repeat(
        &mut self,
        now: Instant,
        repeat_interval: Duration,
        up_action: TriggerAction,
        down_action: TriggerAction,
        events: &mut Vec<ActionEvent>,
    ) {
        let Some(repeat_at) = self.next_repeat_at else {
            return;
        };

        if now < repeat_at {
            return;
        }

        let Some(action) = self.direction.action(up_action, down_action) else {
            self.next_repeat_at = None;
            return;
        };

        let mut next_repeat_at: Instant = repeat_at + repeat_interval;
        while next_repeat_at <= now {
            next_repeat_at += repeat_interval;
        }
        self.next_repeat_at = Some(next_repeat_at);
        events.push(ActionEvent::Trigger(action));
    }
}

#[derive(Debug, Default)]
pub struct InputMapper {
    previous_buttons: MappedButtonState,
    left_trigger_active: bool,
    dpad_direction: VerticalDirection,
    left_stick: RepeatingVerticalInput,
    right_stick: RepeatingVerticalInput,
}

impl InputMapper {
    pub fn update(&mut self, report: &ControllerReport, now: Instant) -> Vec<ActionEvent> {
        let current_buttons: MappedButtonState = MappedButtonState::from_report(report);
        let mut events: Vec<ActionEvent> = Vec::new();

        push_press_edge(
            &mut events,
            self.previous_buttons.l4,
            current_buttons.l4,
            TriggerAction::BringCodexToFront,
        );
        push_press_edge(
            &mut events,
            self.previous_buttons.a,
            current_buttons.a,
            TriggerAction::SubmitMessage,
        );
        push_press_edge(
            &mut events,
            self.previous_buttons.l3,
            current_buttons.l3,
            TriggerAction::OpenPinnedTask,
        );
        push_press_edge(
            &mut events,
            self.previous_buttons.x,
            current_buttons.x,
            TriggerAction::NewTask,
        );
        push_press_edge(
            &mut events,
            self.previous_buttons.y,
            current_buttons.y,
            TriggerAction::NewStandaloneTask,
        );
        push_press_edge(
            &mut events,
            self.previous_buttons.l1,
            current_buttons.l1,
            TriggerAction::EndRealtimeVoice,
        );
        push_press_edge(
            &mut events,
            self.previous_buttons.r1,
            current_buttons.r1,
            TriggerAction::OpenChrome,
        );
        push_press_edge(
            &mut events,
            self.previous_buttons.r3,
            current_buttons.r3,
            TriggerAction::ClearComposerText,
        );
        push_press_edge(
            &mut events,
            self.previous_buttons.r4,
            current_buttons.r4,
            TriggerAction::OpenSlack,
        );
        push_press_edge(
            &mut events,
            self.previous_buttons.plus,
            current_buttons.plus,
            TriggerAction::PinCurrentTask,
        );
        push_press_edge(
            &mut events,
            self.previous_buttons.minus,
            current_buttons.minus,
            TriggerAction::UnpinCurrentTask,
        );

        self.update_left_trigger(report, &mut events);
        push_dictation_edge(&mut events, self.previous_buttons.b, current_buttons.b);
        self.update_dpad(report.dpad, &mut events);
        self.left_stick.update(
            report.left_stick.y,
            now,
            PINNED_TASK_INITIAL_REPEAT_DELAY,
            TriggerAction::PreviousPinnedTask,
            TriggerAction::NextPinnedTask,
            &mut events,
        );
        self.right_stick.update(
            report.right_stick.y,
            now,
            CONVERSATION_SCROLL_INITIAL_REPEAT_DELAY,
            TriggerAction::ScrollConversationUp,
            TriggerAction::ScrollConversationDown,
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
            TriggerAction::PreviousPinnedTask,
            TriggerAction::NextPinnedTask,
            &mut events,
        );
        self.right_stick.push_repeat(
            now,
            CONVERSATION_SCROLL_REPEAT_INTERVAL,
            TriggerAction::ScrollConversationUp,
            TriggerAction::ScrollConversationDown,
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
            events.push(ActionEvent::Trigger(TriggerAction::ToggleRealtimeVoice));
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
        let Some(action) =
            direction.action(TriggerAction::PreviousProject, TriggerAction::NextProject)
        else {
            return;
        };

        events.push(ActionEvent::Trigger(action));
    }
}

fn push_press_edge(
    events: &mut Vec<ActionEvent>,
    was_pressed: bool,
    is_pressed: bool,
    action: TriggerAction,
) {
    if is_pressed && !was_pressed {
        events.push(ActionEvent::Trigger(action));
    }
}

fn push_dictation_edge(events: &mut Vec<ActionEvent>, was_pressed: bool, is_pressed: bool) {
    if is_pressed != was_pressed {
        events.push(ActionEvent::DictationHoldChanged { is_pressed });
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{ActionEvent, InputMapper, TriggerAction};
    use crate::controller::ControllerReport;

    const IDLE_REPORT: [u8; 10] = [0x01, 0x00, 0x00, 0x0f, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00];

    fn parse_report(report: [u8; 10]) -> ControllerReport {
        ControllerReport::parse(&report).expect("valid report")
    }

    #[test]
    fn maps_each_digital_button_on_its_press_edge() {
        let mappings: [(u8, u8, TriggerAction); 11] = [
            (0x04, 0x00, TriggerAction::BringCodexToFront),
            (0x01, 0x00, TriggerAction::SubmitMessage),
            (0x00, 0x20, TriggerAction::OpenPinnedTask),
            (0x08, 0x00, TriggerAction::NewTask),
            (0x10, 0x00, TriggerAction::NewStandaloneTask),
            (0x40, 0x00, TriggerAction::EndRealtimeVoice),
            (0x80, 0x00, TriggerAction::OpenChrome),
            (0x00, 0x40, TriggerAction::ClearComposerText),
            (0x20, 0x00, TriggerAction::OpenSlack),
            (0x00, 0x08, TriggerAction::PinCurrentTask),
            (0x00, 0x04, TriggerAction::UnpinCurrentTask),
        ];

        for (buttons_low, buttons_high, expected_action) in mappings {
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
                vec![ActionEvent::Trigger(expected_action)]
            );
            assert!(mapper.update(&pressed, now).is_empty());
            assert!(mapper.update(&parse_report(IDLE_REPORT), now).is_empty());
            assert_eq!(
                mapper.update(&pressed, now),
                vec![ActionEvent::Trigger(expected_action)]
            );
        }
    }

    #[test]
    fn holds_dictation_until_the_b_button_is_released() {
        let mut mapper: InputMapper = InputMapper::default();
        let now: Instant = Instant::now();
        let pressed: ControllerReport =
            parse_report([0x01, 0x02, 0x00, 0x0f, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00]);

        assert_eq!(
            mapper.update(&pressed, now),
            vec![ActionEvent::DictationHoldChanged { is_pressed: true }]
        );
        assert!(mapper.update(&pressed, now).is_empty());
        assert_eq!(
            mapper.update(&parse_report(IDLE_REPORT), now),
            vec![ActionEvent::DictationHoldChanged { is_pressed: false }]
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
            vec![ActionEvent::Trigger(TriggerAction::ToggleRealtimeVoice)]
        );
        assert!(mapper.update(&pressed, now).is_empty());
        assert!(mapper.update(&parse_report(IDLE_REPORT), now).is_empty());
        assert_eq!(
            mapper.update(&pressed, now),
            vec![ActionEvent::Trigger(TriggerAction::ToggleRealtimeVoice)]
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
            vec![ActionEvent::Trigger(TriggerAction::PreviousPinnedTask)]
        );
        assert!(mapper.tick(now + Duration::from_millis(449)).is_empty());
        assert_eq!(
            mapper.tick(now + Duration::from_millis(450)),
            vec![ActionEvent::Trigger(TriggerAction::PreviousPinnedTask)]
        );
        assert!(mapper.tick(now + Duration::from_millis(799)).is_empty());
        assert_eq!(
            mapper.tick(now + Duration::from_millis(800)),
            vec![ActionEvent::Trigger(TriggerAction::PreviousPinnedTask)]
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
            vec![ActionEvent::Trigger(TriggerAction::PreviousPinnedTask)]
        );
        assert_eq!(
            mapper.update(&stick_down, now + Duration::from_millis(50)),
            vec![ActionEvent::Trigger(TriggerAction::NextPinnedTask)]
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
            vec![ActionEvent::Trigger(TriggerAction::ScrollConversationDown)]
        );
        assert!(mapper.tick(now + Duration::from_millis(79)).is_empty());
        assert_eq!(
            mapper.tick(now + Duration::from_millis(80)),
            vec![ActionEvent::Trigger(TriggerAction::ScrollConversationDown)]
        );
        assert!(mapper.tick(now + Duration::from_millis(119)).is_empty());
        assert_eq!(
            mapper.tick(now + Duration::from_millis(120)),
            vec![ActionEvent::Trigger(TriggerAction::ScrollConversationDown)]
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
            vec![ActionEvent::Trigger(TriggerAction::PreviousProject)]
        );
        assert!(mapper.update(&dpad_up, now).is_empty());
        assert!(mapper.update(&dpad_diagonal, now).is_empty());
        assert_eq!(
            mapper.update(&dpad_down, now),
            vec![ActionEvent::Trigger(TriggerAction::NextProject)]
        );
    }

    #[test]
    fn emits_dictation_release_only_on_a_button_transition() {
        let mut mapper: InputMapper = InputMapper::default();
        let now: Instant = Instant::now();
        let pressed: ControllerReport =
            parse_report([0x01, 0x02, 0x00, 0x0f, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00]);

        assert_eq!(
            mapper.update(&pressed, now),
            vec![ActionEvent::DictationHoldChanged { is_pressed: true }]
        );
        assert_eq!(
            mapper.update(&parse_report(IDLE_REPORT), now),
            vec![ActionEvent::DictationHoldChanged { is_pressed: false }]
        );
        assert!(mapper.update(&parse_report(IDLE_REPORT), now).is_empty());
    }
}
