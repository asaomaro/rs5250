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
fn put_unicode_unit(
    frame: &mut super::frame::Frame,
    ledger: &mut super::limits::Ledger,
    unit: u16,
    fallback: [u8; 2],
    ccsid: u32,
    continued: bool,
) -> Result<(), super::error::DisplayError> {
    use super::{
        error::DisplayError,
        frame::{DbcsRole, PhysicalCell, Translated, UnicodeRole},
    };
    let width = super::unicode_width::count(unit);
    // Roles can survive erasure. Explicit values that overlap internal fill codes
    // need their own identity for editing, reply sizing and restoration (F7/F12).
    let translated = match (continued, unit) {
        (true, 0) => Translated::Scalar('\0'),
        (true, 0xffff) => Translated::Scalar('\u{ffff}'),
        _ => Translated::WireUnit(unit),
    };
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
            scrollbar: None,
            nls: frame.cells[start + i].nls,
            dbcs: if width == 1 {
                frame.cells[start + i].dbcs
            } else if i == 0 {
                DbcsRole::Lead
            } else {
                DbcsRole::Trail
            },
            unicode: Some(role),
            translated,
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
                        super::text_tables::dbcs(ccsid, pair).unwrap_or('\u{FFFD}')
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
    let total = frame.cells.len();
    if start + len <= total {
        track(frame, start, len)?;
    } else {
        let first = total - start;
        let second = len - first;
        track(frame, start, first)?;
        if second > 0 {
            track(frame, 0, second)?;
        }
    }
    if crate::terminal_type::is_dbcs_ccsid(ccsid) {
        if touched {
            track(frame, 0, frame.cells.len() - 1)?;
        }
        translate(frame, ccsid, ledger)?;
    }
    Ok(())
}
/// D9/54 consumes a complete UTF-16BE body. The terminal preserves all units (F6/F11).
pub(super) fn write_unicode(
    body: &[u8],
    offset: usize,
    frame: &mut super::frame::Frame,
    limits: &super::limits::DisplayLimits,
    ledger: &mut super::limits::Ledger,
    ccsid: u32,
) -> Result<Option<u32>, super::error::DisplayError> {
    use super::{error::DisplayError, structured::WRITE_DATA_LENGTH};
    use crate::screen::{error::ScreenResource as R, field::ContinuedSegment};

    let [_, _, high, low, data @ ..] = body else {
        return Err(DisplayError::InvalidOrder { offset });
    };
    if !matches!(u16::from_be_bytes([*high, *low]), 13488 | 17584 | 1200) {
        return Ok(Some(0x10050155));
    }
    let (units, remainder) = data.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(DisplayError::InvalidOrder { offset });
    }

    let start = frame.controls.write_address;
    let mut owner = run_field(frame, start, ledger)?;
    if owner.is_none() {
        // A physical address after a Unicode member's current input end still belongs
        // to that declaration for the host writer (wrap-and-unicode F5/F6).
        for (id, entry) in frame.fields.iter().enumerate() {
            ledger.screen.charge(R::Work, 1)?;
            let spec = entry.spec;
            if spec.continued != ContinuedSegment::None
                && (spec.start..spec.start + spec.len).contains(&start)
            {
                owner = Some(id);
                break;
            }
        }
    }
    let field = owner.map(|id| (id, frame.fields[id].spec));
    if field.is_some_and(|(_, spec)| start == spec.start && units.len() > spec.len) {
        return Ok(Some(WRITE_DATA_LENGTH));
    }
    // Unit count selects the host sense. Physical width protects the complete run and its display extent.
    let mut occupation = 0;
    for &pair in units {
        ledger.screen.charge(R::Work, 8)?;
        occupation = limits.screen.checked_add(
            R::Cells,
            occupation,
            super::unicode_width::count(u16::from_be_bytes(pair)),
        )?;
    }
    if occupation > frame.cells.len().saturating_sub(start) {
        return Err(DisplayError::InvalidAddress { offset });
    }
    let mut continued = false;
    if let Some((id, spec)) = field {
        continued = spec.continued != ContinuedSegment::None;
        if (spec.unicode.is_some() || continued)
            && occupation > spec.len.saturating_sub(start - spec.start)
        {
            // ACS can drop final glyphs at a Unicode field terminator (F11).
            return Ok(Some(WRITE_DATA_LENGTH));
        }
        if continued
            && occupation > 0
            && start != spec.start
            && (super::input::edit::physical_glyph_span(frame, start, ledger)?.start < start
                || super::input::edit::physical_glyph_span(frame, start + occupation - 1, ledger)?
                    .end
                    > start + occupation)
        {
            return Ok(Some(WRITE_DATA_LENGTH));
        }
        if start == spec.start {
            super::control::erase_one(frame, id, false, ccsid, ledger)?;
        }
    }
    for &pair in units {
        let unit = u16::from_be_bytes(pair);
        put_unicode_unit(
            frame,
            ledger,
            unit,
            super::text_tables::fallback(ccsid, unit)?,
            ccsid,
            continued,
        )?;
    }
    // Even an empty Unicode write applies the PS modulo transition, including an EA-produced one-past-end SBA (F52).
    frame.controls.write_address %= frame.cells.len();
    Ok(None)
}
/// SF's direct shift initialization is not an ordinary dirty byte run.
pub(super) fn put_shift(
    frame: &mut super::frame::Frame,
    at: usize,
    host: u8,
    ledger: &mut super::limits::Ledger,
) -> Result<(), super::error::DisplayError> {
    use super::frame::{DbcsRole, Translated, UnicodeRole};
    let unicode = frame.physical(at)?.unicode.is_some() || encoded_run(frame, at, ledger)?;
    ledger
        .screen
        .charge(crate::screen::error::ScreenResource::Work, 1)?;
    let cell = frame.physical_mut(at)?;
    cell.host = host;
    cell.scrollbar = None;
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
    if end > frame.physical_len() {
        return Err(super::error::DisplayError::InvalidFrame);
    }
    for i in 0..len {
        frame.physical_mut(start + i)?.dbcs = if i % 2 == 0 {
            super::frame::DbcsRole::Lead
        } else {
            super::frame::DbcsRole::Trail
        };
    }
    if !len.is_multiple_of(2) {
        frame.physical_mut(end - 1)?.dbcs = super::frame::DbcsRole::Broken;
    }
    Ok(())
}
