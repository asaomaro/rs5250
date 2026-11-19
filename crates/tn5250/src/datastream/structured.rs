//! The WTD order owns the major field's extent so a subparser cannot consume the next order.

use super::{
    commands::Reader,
    error::{DisplayError, UnsupportedFeature},
    frame::Frame,
    grid,
    limits::{DisplayLimits, Ledger},
    text,
};

pub(super) fn apply(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    ccsid: u32,
) -> Result<(), DisplayError> {
    let offset = reader.offset();
    let length = usize::from(reader.word(ledger)?);
    if length < 4 {
        return Err(DisplayError::InvalidOrder { offset });
    }
    let field = reader.bytes(length - 2, ledger)?;
    let body = &field[2..];
    match (field[0], field[1]) {
        (0xd9, 0x54) => text::write_unicode(body, offset, frame, limits, ledger, ccsid),
        (0xd9, 0x60) => grid::define(body, offset, frame, limits, ledger),
        (0xd9, 0x61) => grid::clear_rectangle(body, offset, frame, limits, ledger),
        // ACS D9/5F removes GUI constructs; its three operands have no grid work (grid research F2).
        (0xd9, 0x5f) if body.len() == 3 => Ok(()),
        (0xd9, 0x5f) => Err(DisplayError::InvalidOrder { offset }),
        _ if length < 8 => Err(DisplayError::InvalidOrder { offset }),
        _ => Err(DisplayError::UnsupportedFeature(UnsupportedFeature::Order)),
    }
}
