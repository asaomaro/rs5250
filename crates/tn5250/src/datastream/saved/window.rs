//! The self-save window tail carries layout only. Partial saves use the same complete window list.

use super::{Cursor, Emit, INVALID};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource as D},
        limits::{DisplayLimits, Ledger},
    },
    screen::{
        error::ScreenResource as R,
        geometry::Geometry,
        window::{Window, WindowLabel, WindowSet},
    },
};

pub(super) const FLAG: u16 = 0x0080;
const PER_WINDOW: usize = 33;
const ABSENT: usize = u16::MAX as usize;

/// The immutable tail is validated before reserving any window array.
#[derive(Default)]
pub(super) struct WindowPlan<'a> {
    records: &'a [u8],
    active: Option<usize>,
}

impl<'a> WindowPlan<'a> {
    pub(super) fn parse(
        cursor: &mut Cursor<'a>,
        geometry: Geometry,
        flags: u16,
        limits: &DisplayLimits,
    ) -> Result<Self, DisplayError> {
        if flags & FLAG == 0 {
            return Ok(Self::default());
        }
        let count = usize::from(cursor.word()?);
        let active = usize::from(cursor.word()?);
        if count == 0 || (active != ABSENT && active >= count) {
            return Err(INVALID);
        }
        let bytes = limits.checked_product(D::SavedBytes, count, PER_WINDOW)?;
        let records = cursor.bytes(bytes)?;
        let mut fields = Cursor {
            bytes: records,
            at: 0,
        };
        for _ in 0..count {
            read_window(&mut fields)?
                .validate(geometry)
                .map_err(|_| INVALID)?;
        }
        Ok(Self {
            records,
            active: (active != ABSENT).then_some(active),
        })
    }

    pub(super) fn retained_bytes(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        limits.checked_product(
            D::RetainedBytes,
            self.records.len() / PER_WINDOW,
            size_of::<Window>(),
        )
    }

    pub(super) fn decode(
        self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<WindowSet, DisplayError> {
        ledger.reserve(self.retained_bytes(limits)?)?;
        ledger.screen.charge(R::Work, self.records.len())?;
        let count = self.records.len() / PER_WINDOW;
        let mut reader = Cursor {
            bytes: self.records,
            at: 0,
        };
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            items.push(read_window(&mut reader)?);
        }
        Ok(WindowSet {
            items: items.into_boxed_slice(),
            active: self.active,
        })
    }
}

fn read_window(reader: &mut Cursor<'_>) -> Result<Window, DisplayError> {
    let origin = usize::from(reader.word()?);
    let width = reader.byte()?;
    let depth = reader.byte()?;
    let flags = reader.byte()?;
    if flags & !0xc0 != 0 {
        return Err(INVALID);
    }
    let mut border = [0; 10];
    for value in &mut border {
        *value = reader.word()?;
    }
    Ok(Window {
        origin,
        width,
        depth,
        cursor_restricted: flags & 0x80 != 0,
        pull_down: flags & 0x40 != 0,
        border,
        title: read_label(reader)?,
        footer: read_label(reader)?,
    })
}

fn read_label(reader: &mut Cursor<'_>) -> Result<Option<WindowLabel>, DisplayError> {
    let start = usize::from(reader.word()?);
    let length = reader.word()?;
    match (start, length) {
        (ABSENT, 0) => Ok(None),
        (ABSENT, _) | (_, 0) => Err(INVALID),
        _ => Ok(Some(WindowLabel { start, length })),
    }
}

pub(super) fn size(windows: &WindowSet, limits: &DisplayLimits) -> Result<usize, DisplayError> {
    if windows.items.is_empty() {
        return Ok(0);
    }
    let bytes = limits.checked_product(D::SavedBytes, windows.items.len(), PER_WINDOW)?;
    limits.checked_add(D::SavedBytes, 4, bytes)
}

pub(super) fn emit(windows: &WindowSet, writer: &mut Emit) -> Result<(), DisplayError> {
    if windows.items.is_empty() {
        return Ok(());
    }
    writer.word(windows.items.len())?;
    writer.word(windows.active.unwrap_or(ABSENT))?;
    for window in &windows.items {
        writer.word(window.origin)?;
        writer.byte(window.width)?;
        writer.byte(window.depth)?;
        writer.byte(u8::from(window.cursor_restricted) << 7 | u8::from(window.pull_down) << 6)?;
        for value in window.border {
            writer.word(usize::from(value))?;
        }
        for label in [window.title, window.footer] {
            writer.word(label.map_or(ABSENT, |label| label.start))?;
            writer.word(label.map_or(0, |label| usize::from(label.length)))?;
        }
    }
    Ok(())
}
