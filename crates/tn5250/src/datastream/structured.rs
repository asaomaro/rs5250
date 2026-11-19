//! The WTD order owns the major field's extent so a subparser cannot consume the next order.

use super::{
    commands::Reader,
    error::{DisplayError, UnsupportedFeature},
    frame::Frame,
    grid,
    limits::{DisplayLimits, Ledger},
    mouse, scrollbar, selection, text, window, write,
};

pub(super) fn apply(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    ccsid: u32,
) -> Result<Option<u32>, DisplayError> {
    let offset = reader.offset();
    let length = usize::from(reader.word(ledger)?);
    if length < 4 {
        return Err(DisplayError::InvalidOrder { offset });
    }
    let field = reader.bytes(length - 2, ledger)?;
    let body = &field[2..];
    let result = match (field[0], field[1]) {
        (0xd9, 0x53) => return scrollbar::define(frame, body, ledger, ccsid),
        (0xd9, 0x54) if body.first().is_some_and(|flag| flag & 0x40 != 0) => {
            return text::write_unicode(body, offset, frame, limits, ledger, ccsid);
        }
        (0xd9, 0x54) => return write_ebcdic(body, offset, frame, ledger, ccsid),
        (0xd9, 0x55) => return mouse::define(frame, body, ledger),
        (0xd9, 0x50) => return selection::define(frame, body, ledger, ccsid),
        (0xd9, 0x51) => return window::define(frame, body, limits, ledger, ccsid),
        (0xd9, 0x52) => return Ok(window::unrestrict(frame, body)),
        (0xd9, 0x58) => return selection::remove(frame, body, ledger),
        (0xd9, 0x59) => return window::remove(frame, body, limits, ledger),
        (0xd9, 0x5b) => return scrollbar::remove(frame, body, ledger),
        (0xd9, 0x60) => grid::define(body, offset, frame, limits, ledger),
        (0xd9, 0x61) => grid::clear_rectangle(body, offset, frame, limits, ledger),
        // ACS D9/5F removes GUI constructs; its three operands have no grid work (grid research F2).
        (0xd9, 0x5f) if body.len() == 3 => {
            window::clear(frame, ledger);
            selection::clear(frame, ledger);
            Ok(())
        }
        (0xd9, 0x5f) => return Ok(Some(window::LENGTH_SENSE)),
        _ if length < 8 => Err(DisplayError::InvalidOrder { offset }),
        _ => Err(DisplayError::UnsupportedFeature(UnsupportedFeature::Order)),
    };
    result.map(|()| None)
}

const WRITE_DATA_FIELD: u32 = 0x10050140;
pub(super) const WRITE_DATA_LENGTH: u32 = 0x10050141;

/// ACS ENPTUI5250::processWriteData uses the field's start SBA and its return capacity (F1/F11).
fn write_ebcdic(
    body: &[u8],
    offset: usize,
    frame: &mut Frame,
    ledger: &mut Ledger,
    ccsid: u32,
) -> Result<Option<u32>, DisplayError> {
    use crate::screen::{error::ScreenResource as R, field::ContinuedSegment};

    let [flag, _, data @ ..] = body else {
        return Ok(Some(WRITE_DATA_FIELD));
    };
    if flag & 0x80 == 0 {
        return Ok(Some(WRITE_DATA_FIELD));
    }
    let start = frame.controls.write_address;
    for (id, field) in frame.fields.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        let spec = field.spec;
        if spec.start != start {
            continue;
        }
        if spec.continued != ContinuedSegment::None {
            let sense = super::continued::write::ebcdic(frame, id, data, ccsid, offset, ledger)?;
            if sense.is_none() {
                super::input::edit::wrap::after_host(frame, id, ccsid, ledger)?;
            }
            return Ok(sense);
        }
        if super::field::host_byte_capacity(spec).is_none_or(|capacity| data.len() > capacity) {
            return Ok(Some(WRITE_DATA_LENGTH));
        }
        super::control::erase_one(frame, id, false, ccsid, ledger)?;
        write::host_bytes(frame, data, ledger, ccsid, offset)?;
        super::input::edit::wrap::after_host(frame, id, ccsid, ledger)?;
        return Ok(None);
    }
    Ok(Some(WRITE_DATA_FIELD))
}
