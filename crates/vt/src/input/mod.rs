//! Prepare the user's input before it reaches Telnet or any socket. Named
//! control keys and pasted text have separate validation rules (design D4).

use std::fmt;

use zeroize::Zeroizing;

use crate::{
    codec::{CodecError, Encoding, MAX_TEXT_BYTES, encode},
    geometry::Size,
    screen::Modes,
};

mod mouse;

pub use mouse::{MouseAction, MouseButton, MouseEvent, WheelDirection};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
}

impl Modifiers {
    fn xterm(self) -> Option<u8> {
        let number = 1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.control);
        (number != 1).then_some(number)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Enter,
    Tab,
    Backspace,
    Escape,
    Insert,
    Delete,
    Up,
    Down,
    Right,
    Left,
    Home,
    End,
    PageUp,
    PageDown,
    Function(u8),
    Keypad(Keypad),
    Control(char),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Keypad {
    Enter,
    Digit(u8),
    Add,
    Subtract,
    Multiply,
    Divide,
    Decimal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Backspace {
    Delete,
    Backspace,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputError {
    Limit,
    ControlInText,
    InvalidKey,
    OutsideScreen,
    Codec(CodecError),
}

impl fmt::Display for InputError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "VT input could not be prepared: {self:?}")
    }
}

impl std::error::Error for InputError {}

pub struct Prepared {
    bytes: Zeroizing<Vec<u8>>,
    pub replacements: usize,
}

impl Prepared {
    /// Borrow bytes before Telnet escaping and pacing.
    pub fn expose(&self) -> &[u8] {
        &self.bytes
    }

    fn control(bytes: Vec<u8>) -> Self {
        Self {
            bytes: Zeroizing::new(bytes),
            replacements: 0,
        }
    }
}

impl fmt::Debug for Prepared {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("Prepared")
            .field("bytes", &self.bytes.len())
            .field("replacements", &self.replacements)
            .finish()
    }
}

/// Encode named keys as fixed control bytes independently of text encoding.
pub fn key(
    key: Key,
    modifiers: Modifiers,
    modes: Modes,
    backspace: Backspace,
) -> Result<Prepared, InputError> {
    let letter = match key {
        Key::Up => Some(b'A'),
        Key::Down => Some(b'B'),
        Key::Right => Some(b'C'),
        Key::Left => Some(b'D'),
        Key::Home => Some(b'H'),
        Key::End => Some(b'F'),
        _ => None,
    };
    let modified = modifiers.xterm();
    if let Some(letter) = letter {
        return Ok(Prepared::control(cursor_key(
            letter,
            modified,
            modes.application_cursor,
        )));
    }

    let bytes = match key {
        Key::Function(number @ 1..=4) => cursor_key(b'P' + number - 1, modified, true),
        Key::Function(number @ 5..=20) => {
            tilde_key(FUNCTION_NUMBERS[usize::from(number - 5)], modified)
        }
        Key::Insert => tilde_key(2, modified),
        Key::Delete => tilde_key(3, modified),
        Key::PageUp => tilde_key(5, modified),
        Key::PageDown => tilde_key(6, modified),
        Key::Enter => alt_prefixed(enter(modes), modifiers.alt),
        Key::Tab if modifiers.shift => b"\x1b[Z".to_vec(),
        Key::Tab => alt_prefixed(b"\t", modifiers.alt),
        Key::Backspace => alt_prefixed(
            match backspace {
                Backspace::Delete => b"\x7f",
                Backspace::Backspace => b"\x08",
            },
            modifiers.alt,
        ),
        Key::Escape => alt_prefixed(b"\x1b", modifiers.alt),
        Key::Keypad(key) => keypad(key, modes)?,
        Key::Control(scalar) => alt_prefixed(
            &[control_byte(scalar).ok_or(InputError::InvalidKey)?],
            modifiers.alt,
        ),
        _ => return Err(InputError::InvalidKey),
    };
    Ok(Prepared::control(bytes))
}

const FUNCTION_NUMBERS: [u8; 16] = [
    15, 17, 18, 19, 20, 21, 23, 24, 25, 26, 28, 29, 31, 32, 33, 34,
];

fn cursor_key(letter: u8, modifier: Option<u8>, application: bool) -> Vec<u8> {
    match modifier {
        Some(number) => vec![0x1b, b'[', b'1', b';', b'0' + number, letter],
        None => vec![0x1b, if application { b'O' } else { b'[' }, letter],
    }
}

fn tilde_key(number: u8, modifier: Option<u8>) -> Vec<u8> {
    match modifier {
        Some(modifier) => format!("\x1b[{number};{modifier}~").into_bytes(),
        None => format!("\x1b[{number}~").into_bytes(),
    }
}

fn keypad(key: Keypad, modes: Modes) -> Result<Vec<u8>, InputError> {
    let (normal, application) = match key {
        Keypad::Enter if !modes.application_keypad => return Ok(enter(modes).to_vec()),
        Keypad::Enter => (b'\r', b'M'),
        Keypad::Digit(number @ 0..=9) => (b'0' + number, b'p' + number),
        Keypad::Digit(_) => return Err(InputError::InvalidKey),
        Keypad::Add => (b'+', b'k'),
        Keypad::Subtract => (b'-', b'm'),
        Keypad::Multiply => (b'*', b'j'),
        Keypad::Divide => (b'/', b'o'),
        Keypad::Decimal => (b'.', b'n'),
    };
    Ok(if modes.application_keypad {
        vec![0x1b, b'O', application]
    } else {
        vec![normal]
    })
}

fn enter(modes: Modes) -> &'static [u8] {
    if modes.new_line { b"\r\n" } else { b"\r" }
}

fn control_byte(scalar: char) -> Option<u8> {
    match scalar.to_ascii_uppercase() {
        ' ' | '@' => Some(0),
        alias @ 'A'..='_' => Some(alias as u8 - b'@'),
        '?' => Some(0x7f),
        _ => None,
    }
}

fn alt_prefixed(bytes: &[u8], alt: bool) -> Vec<u8> {
    let mut result = Vec::with_capacity(bytes.len() + usize::from(alt));
    if alt {
        result.push(0x1b);
    }
    result.extend_from_slice(bytes);
    result
}

/// Bound and check the complete text before encoding any part of a send.
pub fn text(text: &str, encoding: Encoding, alt: bool) -> Result<Prepared, InputError> {
    validate_text(text, false)?;
    let encoded = encode(text, encoding).map_err(InputError::Codec)?;
    Ok(Prepared {
        bytes: Zeroizing::new(alt_prefixed(encoded.expose(), alt && !text.is_empty())),
        replacements: encoded.replacements,
    })
}

/// Normalize line endings and wrap only validated paste content. Embedded
/// ESC could otherwise close the bracketed paste before its real boundary.
pub fn paste(text: &str, encoding: Encoding, modes: Modes) -> Result<Prepared, InputError> {
    validate_text(text, true)?;
    let mut normalized = Zeroizing::new(String::with_capacity(text.len()));
    let mut characters = text.chars().peekable();
    while let Some(scalar) = characters.next() {
        if scalar == '\r' && characters.peek() == Some(&'\n') {
            characters.next();
        }
        normalized.push(if scalar == '\n' { '\r' } else { scalar });
    }
    let encoded = encode(&normalized, encoding).map_err(InputError::Codec)?;
    let body = encoded.expose();
    let brackets = modes.bracketed_paste && !body.is_empty();
    let mut bytes = Zeroizing::new(Vec::with_capacity(body.len() + usize::from(brackets) * 12));
    if brackets {
        bytes.extend_from_slice(b"\x1b[200~");
    }
    bytes.extend_from_slice(body);
    if brackets {
        bytes.extend_from_slice(b"\x1b[201~");
    }
    Ok(Prepared {
        bytes,
        replacements: encoded.replacements,
    })
}

fn validate_text(text: &str, paste: bool) -> Result<(), InputError> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(InputError::Limit);
    }
    if text
        .chars()
        .any(|scalar| scalar.is_control() && !(paste && matches!(scalar, '\r' | '\n' | '\t')))
    {
        return Err(InputError::ControlInText);
    }
    Ok(())
}

/// Serialize one mouse event using the negotiated display mode and dimensions.
pub fn mouse(event: MouseEvent, modes: Modes, size: Size) -> Result<Prepared, InputError> {
    mouse::report(event, modes, size).map(Prepared::control)
}

#[cfg(test)]
mod tests;
