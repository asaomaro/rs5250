//! ACS PS5250::setAttributeToPlanes numeric facts, native-screen-model research F4.
//! Hidden colors retain host information where ACS reduces them to green (design attribute exception).
use super::error::ScreenError;

/// Logical color categories are separate from ACS palette plane indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Color {
    Green,
    White,
    Red,
    Turquoise,
    Yellow,
    Pink,
    Blue,
}

/// Only host display attribute bytes 20..3F can construct this value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayAttribute(u8);
impl Default for DisplayAttribute {
    /// Default is an explicit host value, never an unknown-input fallback.
    fn default() -> Self {
        Self(0x20)
    }
}
impl DisplayAttribute {
    /// Reject unknown bytes before flag lookup.
    pub fn new(raw: u8) -> Result<Self, ScreenError> {
        if (0x20..=0x3f).contains(&raw) {
            Ok(Self(raw))
        } else {
            Err(ScreenError::InvalidAttribute)
        }
    }
    /// Preserve the validated host byte for typed metadata.
    pub const fn raw(self) -> u8 {
        self.0
    }
    /// Retain hidden red/yellow/blue rather than the reduced ACS display plane color.
    pub const fn color(self) -> Color {
        match self.0 {
            0x22 | 0x23 | 0x26 => Color::White,
            0x28..=0x2f => Color::Red,
            0x30 | 0x31 | 0x34 | 0x35 => Color::Turquoise,
            0x32 | 0x33 | 0x36 | 0x37 => Color::Yellow,
            0x38 | 0x39 | 0x3c | 0x3d => Color::Pink,
            0x3a | 0x3b | 0x3e | 0x3f => Color::Blue,
            _ => Color::Green,
        }
    }
    /// Actual attribute flags include hidden exceptions, so raw bit patterns alone are insufficient.
    const fn flags(self) -> u8 {
        const FLAGS: [u8; 32] = [
            8, 136, 8, 136, 40, 168, 40, 0, 8, 136, 72, 200, 40, 168, 104, 0, 24, 152, 24, 152, 56,
            184, 56, 16, 8, 136, 8, 136, 40, 168, 40, 16,
        ];
        FLAGS[(self.0 - 0x20) as usize]
    }
    /// Hidden is a privacy decision even when other layout flags remain present.
    pub const fn non_display(self) -> bool {
        self.flags() & 8 == 0
    }
    /// Query observed reverse-video state, including hidden flag suppression.
    pub const fn reverse(self) -> bool {
        self.flags() & 0x80 != 0
    }
    /// Query observed underline state.
    pub const fn underline(self) -> bool {
        self.flags() & 0x20 != 0
    }
    /// Query observed blink state.
    pub const fn blink(self) -> bool {
        self.flags() & 0x40 != 0
    }
    /// Preserve column separators independently of visibility and color.
    pub const fn column_separator(self) -> bool {
        self.flags() & 0x10 != 0
    }
}
