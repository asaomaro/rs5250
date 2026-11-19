//! READ keeps the head's wire format. Each child retains its own declared cells and
//! return budget, with one length-prefixed Unicode body when the head declares Unicode.

use super::{Family, Sink, put, word};
use crate::{
    datastream::{
        error::DisplayError,
        field::host_byte_capacity,
        frame::{Frame, FrameField, PhysicalCell, Translated},
        input::edit::physical_glyph_span,
        limits::Ledger,
    },
    screen::{
        error::ScreenResource as R,
        field::{ContinuedSegment, FieldSpec},
    },
};

/// In a continued field a Scalar U+0000 is explicit, while an erased byte can retain a Unicode role.
fn blank(cell: PhysicalCell) -> bool {
    cell.host == 0
        && matches!(
            cell.translated,
            Translated::WireUnit(0) | Translated::Scalar(' ')
        )
}

fn scan(
    frame: &Frame,
    spec: FieldSpec,
    ledger: &mut Ledger,
    mut unit: impl FnMut(u16, bool, &mut Ledger) -> Result<(), DisplayError>,
) -> Result<(), DisplayError> {
    let width = host_byte_capacity(spec).ok_or(DisplayError::ReplyCapacity)?;
    let budget = if spec.unicode.is_some() {
        width / 2
    } else {
        width
    };
    let mut emitted = 0;
    let end = spec.start + spec.len;
    let mut at = spec.start;
    while at < end {
        let cell = frame.physical(at)?;
        let glyph = physical_glyph_span(frame, at, ledger)?;
        if glyph.start != at || glyph.end > end {
            return Err(DisplayError::ReplyCapacity);
        }
        let mut bytes = [0; 2];
        let is_blank = blank(cell);
        let value: &[u16] = if is_blank {
            &bytes[..1]
        } else {
            match cell.translated {
                Translated::WireUnit(0xffff) => &[],
                Translated::WireUnit(high) if glyph.end - glyph.start == 4 => {
                    let Translated::WireUnit(low) = frame.physical(at + 2)?.translated else {
                        return Err(DisplayError::ReplyCapacity);
                    };
                    bytes = [high, low];
                    &bytes
                }
                Translated::WireUnit(value) => {
                    bytes[0] = value;
                    &bytes[..1]
                }
                Translated::Scalar(ch) => ch.encode_utf16(&mut bytes),
            }
        };
        at = glyph.end;
        // The scanner examines every declared cell even when the reply budget is shorter.
        // Out-of-budget padding is harmless; an extra value or half-surrogate is not (F5/F7).
        if emitted + value.len() > budget {
            if is_blank {
                continue;
            }
            return Err(DisplayError::ReplyCapacity);
        }
        for &value in value {
            unit(value, is_blank, ledger)?;
            emitted += 1;
        }
    }
    ledger.screen.charge(R::Work, budget - emitted)?;
    for _ in emitted..budget {
        unit(0, true, ledger)?;
    }
    Ok(())
}

pub(super) fn field(
    frame: &Frame,
    fields: &[FrameField],
    family: Family,
    sink: &mut impl Sink,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let mut count = 0usize;
    let mut last_value = 0;
    let mut head_units = 0;
    for entry in fields {
        ledger.screen.charge(R::Work, 1)?;
        let spec = entry.spec;
        if spec.continued == ContinuedSegment::None {
            continue;
        }
        let head = spec.continued == ContinuedSegment::First;
        scan(frame, spec, ledger, |_, blank, _| {
            count = count.checked_add(1).ok_or(DisplayError::ReplyCapacity)?;
            if !blank {
                if !head && !family.modified() {
                    // Unframed all-fields data cannot extend a head without shifting the next field.
                    return Err(DisplayError::ReplyCapacity);
                }
                last_value = count;
            }
            Ok(())
        })?;
        if head {
            head_units = count;
        }
    }
    let mut remaining = if family.modified() {
        last_value
    } else {
        head_units
    };
    if family.modified() && remaining != 0 {
        put(sink, 0x10, ledger)?;
        word(
            sink,
            remaining
                .checked_mul(2)
                .ok_or(DisplayError::ReplyCapacity)?,
            ledger,
        )?;
    }
    for entry in fields {
        ledger.screen.charge(R::Work, 1)?;
        if remaining == 0 {
            break;
        }
        if entry.spec.continued != ContinuedSegment::None {
            scan(frame, entry.spec, ledger, |value, blank, ledger| {
                if remaining != 0 {
                    remaining -= 1;
                    let value = if blank && family.cooked() { 32 } else { value };
                    word(sink, usize::from(value), ledger)?;
                }
                Ok(())
            })?;
        }
    }
    Ok(())
}

/// A plain head must decode every Unicode-derived value in the actual emitted stream.
/// SI/SO joins do not reset the shifted pair state (wrap-and-unicode F7).
pub(super) struct PlainProjection {
    ccsid: u32,
    dbcs: bool,
    shifted: bool,
    lead: Option<PhysicalCell>,
}

impl PlainProjection {
    pub(super) fn new(ccsid: u32, mode: crate::screen::field::DbcsType) -> Self {
        let dbcs = crate::terminal_type::is_dbcs_ccsid(ccsid);
        Self {
            ccsid,
            dbcs,
            shifted: dbcs && mode == crate::screen::field::DbcsType::Pure,
            lead: None,
        }
    }

    fn explicit(cell: PhysicalCell) -> bool {
        use crate::datastream::frame::UnicodeRole as U;
        matches!(cell.unicode, Some(U::One | U::Lead | U::Trail)) && !blank(cell)
    }

    fn agrees(cell: PhysicalCell, value: char) -> bool {
        match cell.translated {
            Translated::Scalar(ch) => ch == value,
            Translated::WireUnit(unit) => u32::from(unit) == value as u32,
        }
    }

    pub(super) fn validate_shift(cell: PhysicalCell) -> Result<(), DisplayError> {
        use crate::datastream::frame::DbcsRole as D;
        if Self::explicit(cell)
            && !(matches!(cell.dbcs, D::ShiftOut | D::ShiftIn)
                && cell.translated == Translated::Scalar(' '))
        {
            return Err(DisplayError::ReplyCapacity);
        }
        Ok(())
    }

    pub(super) fn accept(
        &mut self,
        cell: PhysicalCell,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        use crate::datastream::{frame::UnicodeRole as U, text, text_tables};

        if self.dbcs && matches!(cell.host, 14 | 15) {
            Self::validate_shift(cell)?;
            self.finish()?;
            self.lead = None;
            self.shifted = cell.host == 14;
        } else if !self.shifted {
            if Self::explicit(cell) {
                ledger.screen.charge(R::Work, 9)?;
                if cell.unicode != Some(U::One)
                    || cell.host == 0
                    || !Self::agrees(cell, text::byte_text(self.ccsid, cell.host)?)
                {
                    return Err(DisplayError::ReplyCapacity);
                }
            }
        } else if let Some(lead) = self.lead.take() {
            if Self::explicit(lead) || Self::explicit(cell) {
                ledger.screen.charge(R::Work, 16)?;
                let pair = u16::from_be_bytes([lead.host, cell.host]);
                if lead.unicode != Some(U::Lead)
                    || cell.unicode != Some(U::Trail)
                    || !text_tables::dbcs(self.ccsid, pair)
                        .is_ok_and(|value| Self::agrees(lead, value) && Self::agrees(cell, value))
                {
                    return Err(DisplayError::ReplyCapacity);
                }
            }
        } else {
            self.lead = Some(cell);
        }
        Ok(())
    }

    pub(super) fn finish(&self) -> Result<(), DisplayError> {
        if self.lead.is_some_and(Self::explicit) {
            return Err(DisplayError::ReplyCapacity);
        }
        Ok(())
    }
}
