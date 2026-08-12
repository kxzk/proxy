const INPUT_REPORT_ID: u8 = 0x01;
const INPUT_REPORT_LENGTH: usize = 10;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u16)]
pub enum ControllerButton {
    A = 0x0001,
    B = 0x0002,
    L4 = 0x0004,
    X = 0x0008,
    Y = 0x0010,
    R4 = 0x0020,
    L1 = 0x0040,
    R1 = 0x0080,
    LeftTrigger = 0x0100,
    RightTrigger = 0x0200,
    Minus = 0x0400,
    Plus = 0x0800,
    ChessPattern = 0x1000,
    L3 = 0x2000,
    R3 = 0x4000,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ButtonSet(u16);

impl ButtonSet {
    #[must_use]
    pub const fn contains(self, button: ControllerButton) -> bool {
        self.0 & button as u16 != 0
    }

    #[must_use]
    pub const fn pressed_since(self, previous: Self) -> Self {
        Self(self.0 & !previous.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DpadDirection {
    Up,
    UpRight,
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
    Neutral,
    Unknown(u8),
}

impl DpadDirection {
    const fn from_hat_value(hat_value: u8) -> Self {
        match hat_value {
            0x00 => Self::Up,
            0x01 => Self::UpRight,
            0x02 => Self::Right,
            0x03 => Self::DownRight,
            0x04 => Self::Down,
            0x05 => Self::DownLeft,
            0x06 => Self::Left,
            0x07 => Self::UpLeft,
            0x0f => Self::Neutral,
            unknown_value => Self::Unknown(unknown_value),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StickPosition {
    pub x: u8,
    pub y: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ControllerReport {
    pressed_buttons: ButtonSet,
    pub dpad: DpadDirection,
    pub left_stick: StickPosition,
    pub right_stick: StickPosition,
    pub left_trigger: u8,
    pub right_trigger: u8,
}

impl ControllerReport {
    #[must_use]
    pub fn parse(report: &[u8]) -> Option<Self> {
        if report.len() < INPUT_REPORT_LENGTH || report.first() != Some(&INPUT_REPORT_ID) {
            return None;
        }

        Some(Self {
            pressed_buttons: ButtonSet(u16::from_le_bytes([report[1], report[2]])),
            dpad: DpadDirection::from_hat_value(report[3] & 0x0f),
            left_stick: StickPosition {
                x: report[4],
                y: report[5],
            },
            right_stick: StickPosition {
                x: report[6],
                y: report[7],
            },
            right_trigger: report[8],
            left_trigger: report[9],
        })
    }

    #[must_use]
    pub const fn is_pressed(&self, button: ControllerButton) -> bool {
        self.pressed_buttons.contains(button)
    }

    #[must_use]
    pub const fn pressed_buttons(&self) -> ButtonSet {
        self.pressed_buttons
    }
}

#[cfg(test)]
mod tests {
    use super::{ControllerButton, ControllerReport, DpadDirection, StickPosition};

    #[test]
    fn parses_all_report_fields() {
        let report: ControllerReport =
            ControllerReport::parse(&[0x01, 0x04, 0x21, 0x06, 0x00, 0xff, 0xff, 0x00, 0x80, 0x40])
                .expect("valid report");

        assert!(report.is_pressed(ControllerButton::L4));
        assert!(report.is_pressed(ControllerButton::LeftTrigger));
        assert!(report.is_pressed(ControllerButton::L3));
        assert!(!report.is_pressed(ControllerButton::R4));
        assert_eq!(report.dpad, DpadDirection::Left);
        assert_eq!(report.left_stick, StickPosition { x: 0x00, y: 0xff });
        assert_eq!(report.right_stick, StickPosition { x: 0xff, y: 0x00 });
        assert_eq!(report.right_trigger, 0x80);
        assert_eq!(report.left_trigger, 0x40);
    }

    #[test]
    fn parses_all_dpad_directions() {
        let expected_directions: [DpadDirection; 9] = [
            DpadDirection::Up,
            DpadDirection::UpRight,
            DpadDirection::Right,
            DpadDirection::DownRight,
            DpadDirection::Down,
            DpadDirection::DownLeft,
            DpadDirection::Left,
            DpadDirection::UpLeft,
            DpadDirection::Neutral,
        ];
        let hat_values: [u8; 9] = [0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x0f];

        for (hat_value, expected_direction) in hat_values.into_iter().zip(expected_directions) {
            let report: ControllerReport = ControllerReport::parse(&[
                0x01, 0x00, 0x00, hat_value, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00,
            ])
            .expect("valid report");

            assert_eq!(report.dpad, expected_direction);
        }
    }

    #[test]
    fn rejects_short_and_unrelated_reports() {
        assert!(ControllerReport::parse(&[]).is_none());
        assert!(ControllerReport::parse(&[0x01, 0x00]).is_none());
        assert!(
            ControllerReport::parse(&[0x02, 0x00, 0x00, 0x0f, 0x7f, 0x7f, 0x7f, 0x7f, 0x00, 0x00,])
                .is_none()
        );
    }
}
