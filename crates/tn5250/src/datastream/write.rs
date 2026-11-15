//! ACS DS5250/PS5250 operand facts: 20261115-native-display-datastream research F24/F27/F29.
//! Mutation stays on a preflighted private scratch; final attribute propagation happens before projection.
use super::{
    commands::Reader,
    error::{DisplayError, UnsupportedFeature},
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
pub(super) fn put(frame: &mut Frame, byte: u8, ledger: &mut Ledger) -> Result<(), DisplayError> {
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
    let mut preserve_mdt = false;
    if marker.is_some() {
        for field in &frame.fields {
            ledger.screen.charge(R::Work, 1)?;
            if at + 1 >= field.spec.start && at + 1 < field.spec.start + field.spec.len {
                preserve_mdt = true;
                break;
            }
        }
    }
    let input_mdt = preserve_mdt && frame.cells[at].input_mdt;
    frame.cells[at] = PhysicalCell {
        host: byte,
        input_mdt,
        field_attribute: marker.is_some(),
        marker,
        attribute: frame.cells[at].attribute,
    };
    frame.controls.row1_col0 = false;
    frame.controls.write_address = if at == frame.cells.len() - 1 {
        0
    } else {
        at + 1
    };
    Ok(())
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
        field.spec.attribute = frame.cells[field.spec.start].attribute;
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
    wcc1: u8,
    wcc2: u8,
) -> Result<(), DisplayError> {
    super::control::wcc1(frame, wcc1, ledger)?;
    frame.controls.write_address = 0;
    frame.controls.row1_col0 = false;
    orders(reader, frame, limits, ledger, ccsid, false)?;
    preprocess(frame, wcc2, ledger)?;
    Ok(())
}
/// Error text shares real order parsing while IC's cursor effect is immediate only in error mode.
pub(super) fn orders(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    ccsid: u32,
    error_context: bool,
) -> Result<(), DisplayError> {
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
                soh(reader, frame, ledger)?;
            }
            0x02 => {
                ledger.command()?;
                let row = reader.byte(ledger)?;
                let col = reader.byte(ledger)?;
                let byte = reader.byte(ledger)?;
                let (target, _) = address(frame, row, col, false, at)?;
                if target < frame.controls.write_address {
                    return Err(DisplayError::InvalidAddress { offset: at });
                }
                let count = target - frame.controls.write_address + 1;
                ledger.screen.ensure(R::Work, count)?;
                for _ in 0..count {
                    put(frame, byte, ledger)?;
                }
            }
            0x03 => {
                ledger.command()?;
                erase(reader, frame, ledger, at, ccsid)?;
            }
            0x10 => {
                ledger.command()?;
                let len = usize::from(reader.word(ledger)?);
                let data = reader.bytes(len, ledger)?;
                if len
                    > frame
                        .cells
                        .len()
                        .saturating_sub(frame.controls.write_address)
                {
                    return Err(DisplayError::InvalidAddress { offset: at });
                }
                ledger.screen.ensure(R::Work, len)?;
                for &byte in data {
                    put(frame, byte, ledger)?;
                }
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
                reader.bytes(2, ledger)?;
                return Err(DisplayError::UnsupportedFeature(
                    UnsupportedFeature::ExtendedAttribute,
                ));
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
            0x15 => return Err(DisplayError::UnsupportedFeature(UnsupportedFeature::Order)),
            0x1d => {
                ledger.command()?;
                if let Some(next) = next_attribute {
                    if next >= frame.cells.len() {
                        return Err(DisplayError::InvalidAddress { offset: at });
                    }
                    frame.controls.write_address = next;
                    frame.controls.row1_col0 = false;
                }
                let next = super::field::start_field(reader, frame, limits, ledger, at, ccsid)?;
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
                put(frame, order, ledger)?;
                for &byte in tail {
                    put(frame, byte, ledger)?;
                }
            }
        }
    }
    Ok(())
}
/// Deferred WCC2 merges retain cursor suppression and message-off precedence until actual command completion.
fn preprocess(frame: &mut Frame, incoming: u8, ledger: &mut Ledger) -> Result<(), DisplayError> {
    let local = incoming
        | if !((!frame.controls.unlock_pending && frame.controls.keyboard_locked)
            || frame.controls.keyboard_changed)
        {
            0x40
        } else {
            0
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
            let mut target = 0;
            for field in &frame.fields {
                ledger.screen.charge(R::Work, 1)?;
                if !field.spec.ffw.bypass() {
                    target = field.spec.start;
                    break;
                }
            }
            target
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
    frame.controls.aid = 0;
    frame.controls.keyboard_changed = true;
    frame.controls.insert_mode = false;
    frame.controls.unlock_pending = false;
}
/// SOH only accepts currently implemented neutral flags; extensions never silently disappear.
fn soh(
    reader: &mut Reader<'_>,
    frame: &mut Frame,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let at = reader.offset();
    let len = usize::from(reader.byte(ledger)?);
    if !(1..=7).contains(&len) {
        return Err(DisplayError::InvalidOrder { offset: at });
    }
    let data = reader.bytes(len, ledger)?;
    if data[0] & 0xa0 != 0 || (len > 2 && data[2] != 0) || matches!(len, 5 | 6) {
        return Err(DisplayError::UnsupportedFeature(
            UnsupportedFeature::StartOfHeader,
        ));
    }
    super::control::clear_format(frame, ledger)?;
    frame.controls.cursor_move_input = data[0] & 0x10 != 0;
    frame.controls.pf_keys = if len == 7 {
        [data[4], data[5], data[6]]
    } else {
        [0; 3]
    };
    if len > 3 && data[3] > 0 && usize::from(data[3]) <= frame.geometry.rows() {
        frame.controls.message_row = usize::from(data[3]);
    }
    Ok(())
}
/// Each erase selector starts at the updated SBA and checks the same inclusive target independently.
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
    for &selector in selectors {
        if !matches!(selector, 0 | 255) {
            if selector == 5 && crate::terminal_type::is_dbcs_ccsid(ccsid) {
                return Err(DisplayError::UnsupportedFeature(
                    UnsupportedFeature::DbcsProjection,
                ));
            }
            return Err(DisplayError::InvalidOrder { offset: at });
        }
        if target < frame.controls.write_address {
            return Err(DisplayError::InvalidAddress { offset: at });
        }
        let count = target - frame.controls.write_address + 1;
        ledger.screen.charge(R::Work, count)?;
        for cell in &mut frame.cells[frame.controls.write_address..=target] {
            *cell = PhysicalCell {
                host: 0,
                input_mdt: false,
                field_attribute: false,
                marker: None,
                attribute: DisplayAttribute::default(),
            };
        }
        frame.controls.write_address = target + 1;
        frame.controls.row1_col0 = false;
    }
    Ok(())
}
