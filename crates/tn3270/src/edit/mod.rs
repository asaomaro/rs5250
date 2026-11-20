//! Local input and movement on physical cells. Screen state decides the field
//! and the indivisible width of each edit before bytes or MDT are changed.

mod movement;
mod typing;

use std::fmt;

use ts5250_ebcdic::{CodecError, strict::StrictCodec};

use crate::screen::{Data, Field, Screen};

const MAX_INPUT_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditKey {
    Home,
    Tab,
    BackTab,
    Left,
    Right,
    Up,
    Down,
    NewLine,
    Backspace,
    Erase,
    Delete,
    EraseEof,
    EraseInput,
    Dup,
    FieldMark,
    Insert(bool),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditReason {
    Closed,
    WrongMode,
    Locked,
    Protected,
    Full,
    FieldType,
    Encoding,
    InvalidGlyphBoundary,
    Limit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EditError {
    pub reason: EditReason,
    pub applied: usize,
}

impl fmt::Display for EditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:?} after {} applied characters",
            self.reason, self.applied
        )
    }
}

impl std::error::Error for EditError {}

pub(super) struct Editor {
    codec: StrictCodec,
    pub(super) insert: bool,
}

impl Editor {
    pub(super) fn new(ccsid: u32) -> Result<Self, CodecError> {
        let codec = ts5250_ebcdic::codec_for_ccsid(ccsid)?;
        Ok(Self {
            codec: StrictCodec::new(codec.ccsid()).expect("the screen uses an EBCDIC code page"),
            insert: false,
        })
    }
}

#[derive(Clone, Copy)]
struct Region {
    field: Option<Field>,
    start: u16,
    length: u16,
}

impl Region {
    fn at(screen: &Screen, position: u16) -> Self {
        let field = screen.field_at(position);
        let (start, length) = field.map_or((0, screen.dimensions().cells()), |field| {
            (screen.next_position(field.position), field.length)
        });
        Self {
            field,
            start,
            length,
        }
    }

    fn owner(self) -> Option<u16> {
        self.field.map(|field| field.position)
    }

    fn remaining(self, screen: &Screen, position: u16) -> u16 {
        let length = screen.dimensions().cells();
        let offset = (position + length - self.start) % length;
        self.length.saturating_sub(offset)
    }

    fn writable(self, screen: &Screen, position: u16) -> bool {
        self.remaining(screen, position) > 0
            && !self
                .field
                .is_some_and(|field| field.attributes.is_protected())
    }
}

fn position(screen: &Screen, start: u16, delta: i32) -> u16 {
    (i32::from(start) + delta).rem_euclid(i32::from(screen.dimensions().cells())) as u16
}

fn data(screen: &Screen, position: u16) -> Data {
    screen
        .data_at(position)
        .expect("a validated input region contains data")
}

fn clear_data(screen: &mut Screen, at: u16, width: u16) {
    for offset in 0..width {
        let current = position(screen, at, i32::from(offset));
        let previous = data(screen, current);
        screen.replace_data(
            current,
            Data {
                byte: 0,
                graphic: false,
                ..previous
            },
        );
    }
}

fn require_unlocked(screen: &Screen) -> Result<(), EditReason> {
    if screen.keyboard_locked() {
        return Err(EditReason::Locked);
    }
    Ok(())
}
