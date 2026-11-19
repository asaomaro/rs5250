//! The WTD order owns the major field's extent so a subparser cannot consume the next order.

use super::{
    commands::Reader,
    error::{DisplayError, UnsupportedFeature},
    frame::Frame,
    grid,
    limits::{DisplayLimits, Ledger},
    scrollbar, selection, text, window,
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
        (0xd9, 0x54) => text::write_unicode(body, offset, frame, limits, ledger, ccsid),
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
