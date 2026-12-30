//! ACS DS5250/PS5250 operand facts: 20261115-native-display-datastream research F24/F27/F29.
//! Mutation stays on a preflighted private scratch; final attribute propagation happens before projection.
use super::{
    commands::Reader,
    error::DisplayError,
    frame::{Frame, PhysicalCell},
    limits::{DisplayLimits, Ledger},
};
use crate::screen::{attributes::DisplayAttribute, error::ScreenResource as R};

/// Wire coordinates are one-based except the explicit SBA(1,0) default-attribute location.
pub(super) fn address(
    frame: &Frame,
    row: u8,
    col: u8,
    allow_default: bool,
    offset: usize,
) -> Result<(usize, bool), DisplayError> {
    if allow_default && row == 1 && col == 0 {
        return Ok((0, true));
    }
    let row = usize::from(row)
        .checked_sub(1)
        .ok_or(DisplayError::InvalidAddress { offset })?;
    let col = usize::from(col)
        .checked_sub(1)
        .ok_or(DisplayError::InvalidAddress { offset })?;
    let position = frame
        .geometry
        .position(row, col)
        .map_err(|_| DisplayError::InvalidAddress { offset })?;
    Ok((position, false))
}
/// Ordinary data and transparent data both recognize actual attribute marker bytes.
pub(super) fn put(
    frame: &mut Frame,
    byte: u8,
    ledger: &mut Ledger,
    ccsid: u32,
    encoded: bool,
    pure: bool,
) -> Result<bool, DisplayError> {
    ledger.screen.charge(R::Work, 1)?;
    if frame.controls.write_address >= frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    }
    let marker = if (0x20..=0x3f).contains(&byte) {
        Some(DisplayAttribute::new(byte)?)
    } else {
        None
    };
    let at = frame.controls.write_address;
    if crate::terminal_type::is_dbcs_ccsid(ccsid) {
        if frame.cells[at].nls == Some(super::frame::NlsMarker::Begin)
            && !frame.ext_nls_active
            && !pure
        {
            frame.cells[at].nls = None;
        }
        if matches!(byte, 14 | 15)
            && let Some(id) = super::text::run_field(frame, at, ledger)?
            && frame.fields[id].spec.dbcs == crate::screen::field::DbcsType::Either
            && frame.fields[id].spec.start == at
        {
            frame.fields[id].either_active = true;
        }
    }
    let old = frame.cells[at];
    let touched = old.dbcs != super::frame::DbcsRole::None
        || old.field_attribute
        || old.input_mdt
        || matches!(byte, 14 | 15);
    if marker.is_some() && old.dbcs != super::frame::DbcsRole::None {
        super::text::track(frame, 0, frame.cells.len() - 1)?;
    }
    let mut preserve_mdt = false;
    if marker.is_some() {
        for field in &frame.fields {
            ledger.screen.charge(R::Work, 1)?;
            let len = super::field::effective_input_len(frame, &field.spec, ledger)?;
            if at + 1 >= field.spec.start && at + 1 - field.spec.start < len {
                preserve_mdt = true;
                break;
            }
        }
    }
    let input_mdt = preserve_mdt && frame.cells[at].input_mdt;
    frame.cells[at] = PhysicalCell {
        host: byte,
        scrollbar: None,
        unicode: if marker.is_some() {
            old.unicode
        } else if encoded {
            Some(super::frame::UnicodeRole::EncodedByte)
        } else {
            None
        },
        translated: if marker.is_some() {
            super::frame::Translated::Scalar(' ')
        } else if !crate::terminal_type::is_dbcs_ccsid(ccsid) {
            super::frame::Translated::Scalar(super::text::byte_text(ccsid, byte)?)
        } else {
            old.translated
        },
        nls: old.nls,
        dbcs: super::frame::DbcsRole::None,
        input_mdt,
        field_attribute: marker.is_some(),
        marker,
        attribute: old.attribute,
    };
    frame.controls.row1_col0 = false;
    frame.controls.write_address = if at == frame.cells.len() - 1 {
        0
    } else {
        at + 1
    };
    Ok(touched)
}
/// Transparent Data and D9/54 both pass complete runs directly to the PS byte writer.
pub(super) fn host_bytes(
    frame: &mut Frame,
    data: &[u8],
    ledger: &mut Ledger,
    ccsid: u32,
    offset: usize,
) -> Result<(), DisplayError> {
    let start = frame.controls.write_address;
    if data.len() > frame.cells.len().saturating_sub(start) {
        return Err(DisplayError::InvalidAddress { offset });
    }
    ledger.screen.ensure(R::Work, data.len())?;
    let (encoded, pure) = super::text::run_modes(frame, start, ledger)?;
    let mut touched = false;
    for &byte in data {
        touched |= put(frame, byte, ledger, ccsid, encoded, pure)?;
    }
    super::text::finish_run(frame, start, data.len(), touched, ccsid, ledger)
}

/// Resolve attributes from explicit markers/default; stale effective colors cannot survive an overwritten marker.
pub(super) fn finalize(frame: &mut Frame, ledger: &mut Ledger) -> Result<(), DisplayError> {
    ledger.screen.charge(R::Work, frame.cells.len())?;
    let mut attr = frame.row1_default;
    for cell in &mut frame.cells {
        if let Some(marker) = cell.marker {
            attr = marker;
        }
        cell.attribute = attr;
    }
    ledger.screen.charge(R::Work, frame.fields.len())?;
    for field in &mut frame.fields {
        field.spec.attribute = frame
            .cells
            .get(field.spec.start)
            .or_else(|| frame.inactive.get(field.spec.start - frame.cells.len()))
            .ok_or(DisplayError::InvalidFrame)?
            .attribute;
    }
    Ok(())
}
/// WTD resets its write address, but per-record IC/MC may be supplied by an earlier WTD.
pub(super) fn wtd(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    ccsid: u32,
    wcc: (u8, u8),
    aux: &mut super::transaction::Aux,
) -> Result<Option<u32>, DisplayError> {
    super::control::wcc1(frame, wcc.0, ccsid, ledger)?;
    if !frame.controls.cleared_in_record {
        frame.controls.cleared = false;
    }
    frame.controls.restored = false;
    frame.controls.write_address = 0;
    frame.controls.row1_col0 = false;
    let sense = orders(reader, frame, limits, ledger, ccsid, false, aux)?;
    preprocess(frame, wcc.1, ledger)?;
    super::input::gui::set_host_focus(frame, ledger)?;
    super::highlight::settle_cursor(frame, ledger)?;
    Ok(sense)
}
/// Error text shares real order parsing while IC's cursor effect is immediate only in error mode.
pub(super) fn orders(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    ccsid: u32,
    error_context: bool,
    aux: &mut super::transaction::Aux,
) -> Result<Option<u32>, DisplayError> {
    let mut next_attribute = None;
    while reader.remaining() > 0 {
        let byte = reader.peek(ledger)?;
        if byte == 4 {
            break;
        }
        let at = reader.offset();
        let order = reader.byte(ledger)?;
        match order {
            0x01 => {
                ledger.command()?;
                soh(reader, frame, ledger, aux)?;
            }
            0x02 => {
                ledger.command()?;
                let row = reader.byte(ledger)?;
                let col = reader.byte(ledger)?;
                let byte = reader.byte(ledger)?;
                let (target, _) = address(frame, row, col, false, at)?;
                let start = frame.controls.write_address;
                let count = if target >= start {
                    target - start + 1
                } else {
                    frame.cells.len() - start + target + 1
                };
                ledger.screen.ensure(R::Work, count)?;
                let (encoded, pure) = super::text::run_modes(frame, start, ledger)?;
                let mut touched = false;
                for _ in 0..count {
                    touched |= put(frame, byte, ledger, ccsid, encoded, pure)?;
                }
                super::text::finish_run(frame, start, count, touched, ccsid, ledger)?;
            }
            0x03 => {
                ledger.command()?;
                erase(reader, frame, ledger, at, ccsid)?;
            }
            0x10 => {
                ledger.command()?;
                let len = usize::from(reader.word(ledger)?);
                let data = reader.bytes(len, ledger)?;
                host_bytes(frame, data, ledger, ccsid, at)?;
            }
            0x11 => {
                ledger.command()?;
                let row = reader.byte(ledger)?;
                let col = reader.byte(ledger)?;
                let (address, default) = address(frame, row, col, true, at)?;
                frame.controls.write_address = address;
                frame.controls.row1_col0 = default;
                if default && (reader.remaining() == 0 || reader.peek(ledger)? != 0x1d) {
                    return Err(DisplayError::InvalidAddress { offset: at });
                }
                next_attribute = None;
            }
            0x12 => {
                ledger.command()?;
                let kind = reader.byte(ledger)?;
                let value = reader.byte(ledger)?;
                // Consume non-NLS extended attributes (e.g. primary display attr kind=1,
                // foreground color kind=3, reset kind=0 used by SEU) without killing the session.
                if kind == 5 {
                    if !crate::terminal_type::is_dbcs_ccsid(ccsid) {
                        return Err(DisplayError::InvalidOrder { offset: at });
                    }
                    let pos = frame.controls.write_address;
                    if pos >= frame.cells.len() {
                        return Err(DisplayError::InvalidAddress { offset: at });
                    }
                    let mut track_start = pos;
                    let mut updated = true;
                    match value {
                        129 => {
                            let cell = frame
                                .cells
                                .get_mut(pos)
                                .ok_or(DisplayError::InvalidAddress { offset: at })?;
                            cell.nls = Some(super::frame::NlsMarker::Begin);
                            frame.ext_nls_active = true;
                        }
                        128 => {
                            let end = if pos == 0 {
                                if !frame.ext_nls_active {
                                    return Err(DisplayError::InvalidAddress { offset: at });
                                }
                                track_start = frame.cells.len();
                                frame.cells.len() - 1
                            } else {
                                pos - 1
                            };
                            let cell = frame
                                .cells
                                .get_mut(end)
                                .ok_or(DisplayError::InvalidAddress { offset: at })?;
                            cell.nls = Some(super::frame::NlsMarker::End);
                            frame.ext_nls_active = false;
                        }
                        0 => {
                            frame
                                .cells
                                .get_mut(pos)
                                .ok_or(DisplayError::InvalidAddress { offset: at })?
                                .nls = None;
                        }
                        _ => {
                            updated = false;
                        }
                    }
                    if updated {
                        super::text::track(frame, track_start, frame.cells.len() - track_start)?;
                    }
                }
            }
            0x13 | 0x14 => {
                ledger.command()?;
                let row = reader.byte(ledger)?;
                let col = reader.byte(ledger)?;
                let (address, _) = address(frame, row, col, false, at)?;
                if order == 0x13 {
                    frame.controls.ic = Some(address);
                    frame.controls.mc = None;
                    if error_context {
                        frame.controls.cursor = address;
                    } else {
                        frame.controls.home = address;
                    }
                } else {
                    frame.controls.mc = Some(address);
                }
            }
            0x15 => {
                ledger.command()?;
                if let Some(sense) = super::structured::apply(reader, frame, limits, ledger, ccsid)?
                {
                    return Ok(Some(sense));
                }
            }
            0x1d => {
                ledger.command()?;
                if let Some(next) = next_attribute {
                    if next >= frame.cells.len() {
                        return Err(DisplayError::InvalidAddress { offset: at });
                    }
                    frame.controls.write_address = next;
                    frame.controls.row1_col0 = false;
                }
                let Some(next) =
                    super::field::start_field(reader, frame, limits, ledger, at, ccsid)?
                else {
                    return Ok(Some(super::field::FIELD_DEFINITION_SENSE));
                };
                // DS's remembered address zero means no reposition, even for retained start-zero reuse (F25).
                next_attribute = (next != 0).then_some(next);
            }
            _ => {
                let tail = reader.literal_tail(ledger)?;
                if tail.len()
                    >= frame
                        .cells
                        .len()
                        .saturating_sub(frame.controls.write_address)
                {
                    return Err(DisplayError::InvalidAddress { offset: at });
                }
                ledger.screen.ensure(R::Work, tail.len() + 1)?;
                let start = frame.controls.write_address;
                let (encoded, pure) = super::text::run_modes(frame, start, ledger)?;
                let mut touched = put(frame, order, ledger, ccsid, encoded, pure)?;
                for &byte in tail {
                    touched |= put(frame, byte, ledger, ccsid, encoded, pure)?;
                }
                super::text::finish_run(frame, start, tail.len() + 1, touched, ccsid, ledger)?;
            }
        }
    }
    Ok(None)
}
/// Deferred WCC2 merges retain cursor suppression and message-off precedence until actual command completion.
pub(super) fn preprocess(
    frame: &mut Frame,
    incoming: u8,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    // DS5250::preprocessWCC2 suppresses unlock as well as cursor movement when the keyboard is already unlocked.
    // Keeping bit8 here would incorrectly unlock a later WCC1 lock in the same command stream.
    let local = if !((!frame.controls.unlock_pending && frame.controls.keyboard_locked)
        || frame.controls.keyboard_changed)
    {
        (incoming | 0x40) & !8
    } else {
        incoming
    };
    frame.controls.pending_cc2 |= local & 0x4f;
    if local & 2 != 0 && local & 1 == 0 {
        frame.controls.pending_cc2 &= !1;
    }
    frame.controls.preprocessed = true;
    if local & 0x40 == 0 {
        frame.controls.pending_cc2 &= !0x40;
    }
    if frame.controls.pending_cc2 & 0x40 == 0 {
        let cursor = if let Some(ic) = frame.controls.ic {
            ic
        } else {
            let mut target = None;
            for field in &frame.fields {
                ledger.screen.charge(R::Work, 1)?;
                if !field.spec.ffw.bypass() {
                    target = Some(field.spec.start);
                    break;
                }
            }
            if let Some(target) = target {
                target
            } else {
                super::input::gui::first_position(frame, ledger)?.unwrap_or(0)
            }
        };
        frame.controls.cursor = cursor;
        frame.controls.home = cursor;
    }
    if let Some(mc) = frame.controls.mc {
        frame.controls.cursor = mc;
    }
    Ok(())
}
/// Actual initKeyboard effects are needed by zero-WCC SF/SOH, without implementing keyboard editing.
pub(super) fn init_keyboard(frame: &mut Frame) {
    frame.controls.keyboard_locked = !frame.controls.error_mode;
    frame.controls.pending_read = 0;
    frame.controls.read_pending = false;
    frame.controls.set_pending_aid(0, None);
    frame.controls.keyboard_changed = true;
    frame.controls.insert_mode = false;
    frame.controls.unlock_pending = false;
}
/// SOH accepts lengths 1..=7 and ignores unimplemented header flags/resequencing fields like ACS.
fn soh(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    ledger: &mut Ledger,
    aux: &mut super::transaction::Aux,
) -> Result<(), DisplayError> {
    let at = reader.offset();
    let len = usize::from(reader.byte(ledger)?);
    if !(1..=7).contains(&len) {
        return Err(DisplayError::InvalidOrder { offset: at });
    }
    let data = reader.bytes(len, ledger)?;
    super::control::clear_format(frame, aux, ledger)?;
    aux.set_host_cursor_input(frame, data[0] & 0x10 != 0)?;
    let mut pf_keys = [0u8; 3];
    if len >= 5 {
        for (dst, &src) in pf_keys.iter_mut().zip(&data[4..]) {
            *dst = src;
        }
    }
    frame.controls.pf_keys = pf_keys;
    if len > 3 && data[3] > 0 && usize::from(data[3]) <= frame.geometry.rows() {
        frame.controls.message_row = usize::from(data[3]);
    }
    Ok(())
}
/// Each erase selector starts at the updated SBA and wraps cleanly at screen end.
fn erase(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    ledger: &mut Ledger,
    at: usize,
    ccsid: u32,
) -> Result<(), DisplayError> {
    let row = reader.byte(ledger)?;
    let col = reader.byte(ledger)?;
    let len = usize::from(reader.byte(ledger)?);
    if !(2..=5).contains(&len) {
        return Err(DisplayError::InvalidOrder { offset: at });
    }
    let selectors = reader.bytes(len - 1, ledger)?;
    let (target, _) = address(frame, row, col, false, at)?;
    let total_cells = frame.cells.len();
    for &selector in selectors {
        if selector == 5 && !crate::terminal_type::is_dbcs_ccsid(ccsid) {
            return Err(DisplayError::InvalidOrder { offset: at });
        }
        let start = frame.controls.write_address % total_cells;
        let count = if target >= start {
            target - start + 1
        } else {
            total_cells - start + target + 1
        };
        ledger.screen.charge(R::Work, count)?;
        for step in 0..count {
            let idx = (start + step) % total_cells;
            let cell = &mut frame.cells[idx];
            match selector {
                5 => {
                    if crate::terminal_type::is_dbcs_ccsid(ccsid) {
                        cell.nls = None;
                    }
                }
                0 | 255 => {
                    let old = *cell;
                    *cell = PhysicalCell {
                        host: 0,
                        scrollbar: None,
                        translated: super::frame::Translated::WireUnit(0),
                        unicode: old.unicode,
                        dbcs: old.dbcs,
                        nls: if selector == 255 && crate::terminal_type::is_dbcs_ccsid(ccsid) {
                            None
                        } else {
                            old.nls
                        },
                        input_mdt: false,
                        field_attribute: false,
                        marker: None,
                        attribute: DisplayAttribute::default(),
                    };
                }
                // Consume unimplemented extended-attribute erase selectors (e.g. 1, 2, 3) safely.
                _ => {}
            }
        }
        frame.controls.write_address = target + 1;
        frame.controls.row1_col0 = false;
    }
    Ok(())
}
