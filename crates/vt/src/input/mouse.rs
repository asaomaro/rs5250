use crate::{
    geometry::Size,
    screen::{Modes, MouseEncoding, MouseMode},
};

use super::{InputError, Modifiers};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

impl MouseButton {
    fn code(self) -> u8 {
        match self {
            Self::Left => 0,
            Self::Middle => 1,
            Self::Right => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WheelDirection {
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseAction {
    Press(MouseButton),
    Release(MouseButton),
    Motion(Option<MouseButton>),
    Wheel(WheelDirection),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MouseEvent {
    pub action: MouseAction,
    pub row: u16,
    pub column: u16,
    pub modifiers: Modifiers,
}

pub(super) fn report(event: MouseEvent, modes: Modes, size: Size) -> Result<Vec<u8>, InputError> {
    if event.row >= size.rows() || event.column >= size.columns() {
        return Err(InputError::OutsideScreen);
    }
    if modes.mouse == MouseMode::Off
        || matches!(
            (modes.mouse, event.action),
            (MouseMode::Click, MouseAction::Motion(_))
                | (MouseMode::Drag, MouseAction::Motion(None))
        )
    {
        return Ok(Vec::new());
    }

    let released = matches!(event.action, MouseAction::Release(_));
    let code = match event.action {
        MouseAction::Press(button) | MouseAction::Release(button) => button.code(),
        MouseAction::Motion(button) => 32 + button.map_or(3, MouseButton::code),
        MouseAction::Wheel(WheelDirection::Up) => 64,
        MouseAction::Wheel(WheelDirection::Down) => 65,
    };
    let modifiers = 4 * u8::from(event.modifiers.shift)
        + 8 * u8::from(event.modifiers.alt)
        + 16 * u8::from(event.modifiers.control);
    let row = event.row + 1;
    let column = event.column + 1;
    if modes.mouse_encoding == MouseEncoding::Sgr {
        let final_byte = if released { 'm' } else { 'M' };
        return Ok(format!("\x1b[<{};{column};{row}{final_byte}", code + modifiers).into_bytes());
    }
    if row > 223 || column > 223 {
        return Ok(Vec::new());
    }
    let button = if released { 3 } else { code };
    Ok(vec![
        0x1b,
        b'[',
        b'M',
        32 + button + modifiers,
        (32 + column) as u8,
        (32 + row) as u8,
    ])
}
