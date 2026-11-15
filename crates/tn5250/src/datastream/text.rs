//! Private display text facts: ACS CodePage::sb2uni/fakeDisplaySBChar, root research F30/D13.
//! Decoded display semantics remain separate from private host bytes and wire Unicode units.
/// CodePage::sb2uni/fakeDisplaySBChar display facts keep control/NBSP/replacement normalization in one owner.
pub(super) fn display_char(decoded: u32) -> char {
    match decoded {
        31 => '\u{2588}',
        0..=30 | 128..=160 | 0xfffd => ' ',
        _ => char::from_u32(decoded).unwrap_or(' '),
    }
}

/// Unicode units retain physical fallback and exact wire identity; public scalar grouping happens only during projection.
pub(super) fn put_unicode_unit(
    frame: &mut super::frame::Frame,
    ledger: &mut super::limits::Ledger,
    unit: u16,
    fallback: [u8; 2],
    ccsid: u32,
) -> Result<(), super::error::DisplayError> {
    use super::{
        error::DisplayError,
        frame::{DbcsRole, PhysicalCell, Translated, UnicodeRole},
    };
    let width = super::unicode_width::count(unit);
    let start = frame.controls.write_address;
    let end = start
        .checked_add(width)
        .ok_or(DisplayError::InvalidAddress { offset: 0 })?;
    if end > frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    }
    // The canonical table has at most eight binary table visits, plus each physical output visit.
    ledger
        .screen
        .charge(crate::screen::error::ScreenResource::Work, 8 + width)?;
    for (i, &host) in fallback[..width].iter().enumerate() {
        let role = if width == 1 {
            UnicodeRole::One
        } else if i == 0 {
            UnicodeRole::Lead
        } else {
            UnicodeRole::Trail
        };
        frame.cells[start + i] = PhysicalCell {
            host,
            nls: frame.cells[start + i].nls,
            dbcs: if width == 1 {
                frame.cells[start + i].dbcs
            } else if i == 0 {
                DbcsRole::Lead
            } else {
                DbcsRole::Trail
            },
            unicode: Some(role),
            translated: Translated::WireUnit(unit),
            marker: None,
            attribute: frame.cells[start + i].attribute,
            input_mdt: false,
            field_attribute: false,
        };
    }
    frame.controls.write_address = if end == frame.cells.len() { 0 } else { end };
    frame.controls.row1_col0 = false;
    if frame.cells[start..end]
        .iter()
        .any(|c| c.dbcs != DbcsRole::None || c.field_attribute || c.input_mdt)
        && crate::terminal_type::is_dbcs_ccsid(ccsid)
    {
        track(frame, 0, frame.cells.len() - 1)?;
    }
    Ok(())
}

/// Dirty intervals are half-open and retain the exact exclusive endpoint; Size-1 and Size are different facts (D23).
pub(super) fn track(
    frame: &mut super::frame::Frame,
    start: usize,
    len: usize,
) -> Result<(), super::error::DisplayError> {
    let end = start
        .checked_add(len)
        .ok_or(super::error::DisplayError::InvalidFrame)?;
    if end > frame.cells.len() {
        return Err(super::error::DisplayError::InvalidFrame);
    }
    frame.dirty = Some(if let Some((a, b)) = frame.dirty {
        (a.min(start), b.max(end))
    } else {
        (start, end)
    });
    Ok(())
}
/// Every lookup uses current translated extent and declaration order rather than cached byte content.
pub(super) fn run_field(
    frame: &super::frame::Frame,
    start: usize,
    ledger: &mut super::limits::Ledger,
) -> Result<Option<usize>, super::error::DisplayError> {
    for (id, field) in frame.fields.iter().enumerate() {
        ledger
            .screen
            .charge(crate::screen::error::ScreenResource::Work, 1)?;
        let len = super::field::effective_input_len(frame, &field.spec, ledger)?;
        if start >= field.spec.start && start - field.spec.start < len {
            return Ok(Some(id));
        }
    }
    Ok(None)
}
/// Unicode tagging and Pure NLS preservation both use the first field at the byte run's starting address.
pub(super) fn run_modes(
    frame: &super::frame::Frame,
    start: usize,
    ledger: &mut super::limits::Ledger,
) -> Result<(bool, bool), super::error::DisplayError> {
    Ok(
        run_field(frame, start, ledger)?.map_or((false, false), |id| {
            (
                frame.fields[id].spec.unicode.is_some(),
                frame.fields[id].spec.dbcs == crate::screen::field::DbcsType::Pure,
            )
        }),
    )
}
/// Direct SB helpers use the Unicode metadata part of the same bounded field lookup.
pub(super) fn encoded_run(
    frame: &super::frame::Frame,
    start: usize,
    ledger: &mut super::limits::Ledger,
) -> Result<bool, super::error::DisplayError> {
    Ok(run_modes(frame, start, ledger)?.0)
}
/// SBCS writes update text immediately; DBCS writes preserve pending text until the actual per-run translation.
pub(super) fn byte_text(ccsid: u32, byte: u8) -> Result<char, super::error::DisplayError> {
    let codec =
        ts5250_ebcdic::codec_for_ccsid(ccsid).map_err(|_| super::error::DisplayError::Encoding)?;
    Ok(if byte == 0x1c {
        '*'
    } else if byte == 0x1e {
        ';'
    } else {
        display_char(codec.decode_byte(byte))
    })
}
/// The source starts each dirty interval with fresh local mode/buffer state, without preceding-context reconstruction.
pub(super) fn translate(
    frame: &mut super::frame::Frame,
    ccsid: u32,
    ledger: &mut super::limits::Ledger,
) -> Result<(), super::error::DisplayError> {
    use super::{
        error::DisplayError,
        frame::{DbcsRole as D, NlsMarker as N, Translated as T, UnicodeRole as U},
    };
    let Some((start, end)) = frame.dirty else {
        return Ok(());
    };
    if start > end || end > frame.physical_len() {
        return Err(DisplayError::InvalidFrame);
    }
    let (mut sosi, mut nls, mut first, mut finish) = (false, false, false, false);
    let mut lead = 0;
    ledger
        .screen
        .charge(crate::screen::error::ScreenResource::Work, end - start)?;
    for i in start..end {
        let cell = frame.physical(i)?;
        if cell.nls == Some(N::Begin) || cell.unicode == Some(U::Lead) {
            if !sosi && !nls {
                first = true;
            }
            nls = true;
        } else if cell.nls == Some(N::End) || cell.unicode == Some(U::Trail) {
            nls = false;
            let previous = i
                .checked_sub(1)
                .ok_or(DisplayError::InvalidAddress { offset: 0 })?;
            if frame.physical(previous)?.dbcs == D::Lead {
                nls = true;
                finish = true;
            }
        }
        if cell.field_attribute || cell.input_mdt {
            if (sosi || nls) && !first {
                let previous = i.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
                frame.physical_mut(previous)?.translated =
                    T::Scalar(byte_text(ccsid, frame.physical(previous)?.host)?);
                frame.physical_mut(previous)?.dbcs = D::Broken;
            }
            sosi = false;
            first = true;
            continue;
        } else if cell.host == 14 {
            if (sosi || nls) && !first {
                let previous = i.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
                frame.physical_mut(previous)?.translated =
                    T::Scalar(byte_text(ccsid, frame.physical(previous)?.host)?);
                frame.physical_mut(previous)?.dbcs = D::Broken;
            }
            sosi = true;
            first = true;
            frame.physical_mut(i)?.translated = T::Scalar(' ');
            frame.physical_mut(i)?.dbcs = D::ShiftOut;
        } else if cell.host == 15 {
            if (sosi || nls) && !first {
                let previous = i.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
                frame.physical_mut(previous)?.translated = T::WireUnit(8);
            }
            sosi = false;
            first = true;
            frame.physical_mut(i)?.translated = T::Scalar(' ');
            frame.physical_mut(i)?.dbcs = D::ShiftIn;
        } else if sosi || nls {
            if first {
                lead = cell.host;
                frame.physical_mut(i)?.dbcs = D::Lead;
                first = false;
            } else {
                let previous = i.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
                if frame.physical(previous)?.unicode != Some(U::Lead)
                    && cell.unicode != Some(U::Trail)
                {
                    ledger
                        .screen
                        .charge(crate::screen::error::ScreenResource::Work, 16)?;
                    let pair = u16::from_be_bytes([lead, cell.host]);
                    let decoded = if pair == 0x1c1c {
                        '＊'
                    } else if pair == 0x1e1e {
                        '；'
                    } else {
                        super::text_tables::dbcs(ccsid, pair)?
                    };
                    frame.physical_mut(previous)?.translated = T::Scalar(decoded);
                    frame.physical_mut(i)?.translated = T::Scalar(decoded);
                }
                frame.physical_mut(i)?.dbcs = D::Trail;
                first = true;
            }
        } else {
            frame.physical_mut(i)?.dbcs = D::None;
            if cell.unicode != Some(U::One) {
                frame.physical_mut(i)?.translated = T::Scalar(byte_text(ccsid, cell.host)?);
            }
        }
        if finish {
            nls = false;
            finish = false;
        }
    }
    frame.dirty = None;
    Ok(())
}

/// One completed PS byte run owns its dirty update and immediate DBCS translation timing.
pub(super) fn finish_run(
    frame: &mut super::frame::Frame,
    start: usize,
    len: usize,
    touched: bool,
    ccsid: u32,
    ledger: &mut super::limits::Ledger,
) -> Result<(), super::error::DisplayError> {
    track(frame, start, len)?;
    if crate::terminal_type::is_dbcs_ccsid(ccsid) {
        if touched {
            track(frame, 0, frame.cells.len() - 1)?;
        }
        translate(frame, ccsid, ledger)?;
    }
    Ok(())
}
/// Only measured CCSID-based UTF16 data is supported; odd trailing bytes are rejected instead of silently discarded.
pub(super) fn wdsf(
    reader: &mut super::commands::Reader<'_>,
    frame: &mut super::frame::Frame,
    limits: &super::limits::DisplayLimits,
    ledger: &mut super::limits::Ledger,
    ccsid: u32,
) -> Result<(), super::error::DisplayError> {
    use super::error::{DisplayError, UnsupportedFeature};
    let offset = reader.offset();
    let length = usize::from(reader.word(ledger)?);
    if length < 8 {
        return Err(DisplayError::InvalidOrder { offset });
    }
    let body = reader.bytes(length - 2, ledger)?;
    if body[0] != 0xd9 || body[1] != 0x54 || body[2] & 0x40 == 0 {
        return Err(DisplayError::UnsupportedFeature(UnsupportedFeature::Order));
    }
    let encoding = u16::from_be_bytes([body[4], body[5]]);
    if !matches!(encoding, 13488 | 17584 | 1200) {
        return Err(DisplayError::Encoding);
    }
    let data = &body[6..];
    if !data.len().is_multiple_of(2) {
        return Err(DisplayError::InvalidOrder { offset });
    }
    let start = frame.controls.write_address;
    for id in 0..frame.fields.len() {
        ledger
            .screen
            .charge(crate::screen::error::ScreenResource::Work, 1)?;
        let spec = frame.fields[id].spec;
        let input = super::field::effective_input_len(frame, &spec, ledger)?;
        if start >= spec.start && start - spec.start < input {
            if start == spec.start {
                if spec.len < data.len() {
                    return Err(DisplayError::InvalidField { offset });
                }
                super::control::erase_one(frame, id, false, ledger)?;
            }
            break;
        }
    }
    // Preflight the whole unit stream before the first write: modulo is allowed only after a fitting complete run.
    let mut occupation = 0;
    for pair in data.as_chunks::<2>().0 {
        ledger
            .screen
            .charge(crate::screen::error::ScreenResource::Work, 8)?;
        occupation = limits.screen.checked_add(
            crate::screen::error::ScreenResource::Cells,
            occupation,
            super::unicode_width::count(u16::from_be_bytes([pair[0], pair[1]])),
        )?;
    }
    if occupation > frame.cells.len().saturating_sub(start) {
        return Err(DisplayError::InvalidAddress { offset });
    }
    for pair in data.as_chunks::<2>().0 {
        let unit = u16::from_be_bytes([pair[0], pair[1]]);
        put_unicode_unit(
            frame,
            ledger,
            unit,
            super::text_tables::fallback(ccsid, unit)?,
            ccsid,
        )?;
    }
    // Even an empty Unicode write applies the PS modulo transition, including an EA-produced one-past-end SBA (F52).
    frame.controls.write_address %= frame.cells.len();
    Ok(())
}

/// SF's direct shift initialization is not an ordinary dirty byte run.
pub(super) fn put_shift(
    frame: &mut super::frame::Frame,
    at: usize,
    host: u8,
    ledger: &mut super::limits::Ledger,
) -> Result<(), super::error::DisplayError> {
    use super::frame::{DbcsRole, Translated, UnicodeRole};
    let unicode = frame
        .cells
        .get(at)
        .ok_or(super::error::DisplayError::InvalidFrame)?
        .unicode
        .is_some()
        || encoded_run(frame, at, ledger)?;
    ledger
        .screen
        .charge(crate::screen::error::ScreenResource::Work, 1)?;
    let cell = &mut frame.cells[at];
    cell.host = host;
    cell.translated = Translated::Scalar(' ');
    cell.unicode = unicode.then_some(UnicodeRole::One);
    cell.dbcs = if host == 14 {
        DbcsRole::ShiftOut
    } else {
        DbcsRole::ShiftIn
    };
    cell.marker = None;
    cell.field_attribute = false;
    cell.input_mdt = false;
    Ok(())
}
/// SF sets pair roles without translating the old displayed values or registering a dirty interval.
pub(super) fn set_pairs(
    frame: &mut super::frame::Frame,
    start: usize,
    len: usize,
    ledger: &mut super::limits::Ledger,
) -> Result<(), super::error::DisplayError> {
    ledger
        .screen
        .charge(crate::screen::error::ScreenResource::Work, len)?;
    let end = start
        .checked_add(len)
        .ok_or(super::error::DisplayError::InvalidFrame)?;
    let cells = frame
        .cells
        .get_mut(start..end)
        .ok_or(super::error::DisplayError::InvalidFrame)?;
    for (i, cell) in cells.iter_mut().enumerate() {
        cell.dbcs = if i % 2 == 0 {
            super::frame::DbcsRole::Lead
        } else {
            super::frame::DbcsRole::Trail
        };
    }
    if !len.is_multiple_of(2) {
        frame.cells[end - 1].dbcs = super::frame::DbcsRole::Broken;
    }
    Ok(())
}
