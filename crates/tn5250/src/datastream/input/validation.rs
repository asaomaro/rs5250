//! ACS Field5250::checkMandatoryFillField/isAllNulls/isFieldFull/checkModulusField facts, native-display-input F76/D35.
//! Declared Host extent owns completion checks; dynamic input length and READ-return length remain separate policies.
use super::super::{
    error::DisplayError,
    frame::{Frame, FrameField},
    limits::{DisplayLimits, Ledger},
};
use crate::screen::{error::ScreenResource as R, field::Shift};

/// Completion inspects the declared field, excluding only the reserved signed slot; no public masked text or dynamic extent substitutes for it.
fn declared_body<'a>(
    frame: &'a Frame,
    field: &FrameField,
) -> Result<&'a [super::super::frame::PhysicalCell], DisplayError> {
    let end = field
        .spec
        .start
        .checked_add(field.spec.len)
        .ok_or(DisplayError::InvalidFrame)?;
    let end = end
        .checked_sub(usize::from(field.spec.ffw.shift() == Shift::SignedNumeric))
        .ok_or(DisplayError::InvalidFrame)?;
    frame
        .cells
        .get(field.spec.start..end)
        .ok_or(DisplayError::InvalidFrame)
}
/// Mandatory fill permits unmodified fields and either wholly Null or wholly occupied Host contents (F76).
pub(super) fn mandatory_fill(
    frame: &Frame,
    id: usize,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    ledger.screen.charge(R::Work, 1)?;
    let field = frame.fields.get(id).ok_or(DisplayError::InvalidFrame)?;
    if !field.spec.ffw.mandatory_fill() || !field.spec.ffw.modified() {
        return Ok(true);
    }
    let cells = declared_body(frame, field)?;
    ledger.screen.charge(R::Work, cells.len())?;
    let mut all_null = true;
    let mut full = true;
    for cell in cells {
        all_null &= cell.host == 0;
        full &= cell.host != 0;
    }
    Ok(all_null || full)
}
/// The single screen-owned checksum kernel reads a bounded borrowed Host iterator and shares cumulative Work with editing/navigation.
pub(super) fn modulus(
    frame: &Frame,
    id: usize,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    ledger.screen.charge(R::Work, 1)?;
    let field = frame.fields.get(id).ok_or(DisplayError::InvalidFrame)?;
    let Some(kind) = field.spec.self_check else {
        return Ok(true);
    };
    let cells = declared_body(frame, field)?;
    limits.screen.check(R::RawBytes, cells.len())?;
    // A source field of at most one data byte has no separate check digit; unlike the public raw kernel, an empty signed body is valid here.
    if cells.len() <= 1 {
        ledger.screen.charge(R::Work, cells.len())?;
        return Ok(true);
    }
    Ok(crate::screen::validation::self_check_with(
        cells.iter().map(|cell| cell.host),
        kind,
        &mut ledger.screen,
    )?)
}
/// Leaving order is mandatory fill before modulus; a domain rejection is distinct from a resource error and preserves accepted edits.
pub(super) fn leaving(
    frame: &Frame,
    id: usize,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Option<u8>, DisplayError> {
    if !mandatory_fill(frame, id, ledger)? {
        return Ok(Some(20));
    }
    if !modulus(frame, id, limits, ledger)? {
        return Ok(Some(21));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The input caller's existing Work remains charged through the screen-owned checksum kernel; no per-helper reset is permitted.
    #[test]
    fn shared_checksum_preserves_existing_work_and_exact_boundary() {
        let limits = crate::screen::limits::ScreenLimits {
            max_work: 5,
            ..Default::default()
        };
        let mut budget = crate::screen::limits::Budget::new(limits);
        budget.charge(R::Work, 2).unwrap();
        assert!(
            crate::screen::validation::self_check_with(
                [0xf1, 0xf2, 0xf5].into_iter(),
                crate::screen::field::SelfCheck::Mod10,
                &mut budget
            )
            .unwrap()
        );
        assert_eq!(budget.used(R::Work), 5);
        assert!(
            crate::screen::validation::self_check_with(
                [0xf1, 0xf2, 0xf5].into_iter(),
                crate::screen::field::SelfCheck::Mod10,
                &mut budget
            )
            .is_err()
        );
        assert_eq!(budget.used(R::Work), 5);
    }
}

/// Explicit completion keys have distinct source gates; no public keycode or arbitrary control byte crosses this boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Finish {
    Exit,
    Plus,
    Minus,
}
/// Canonical filler emission preserves destination NLS through the existing input producer, including native odd-prefix One space (D38).
fn filler(
    buffer: &mut super::edit::Buffer,
    mut at: usize,
    end: usize,
    wide: bool,
    zero: bool,
    unicode: bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use super::character::{Encoding, Prepared};
    use crate::screen::model::Columns;
    if wide && !(end - at).is_multiple_of(2) {
        super::edit::put_prepared(
            buffer,
            at,
            Prepared {
                input: ' ',
                display: ' ',
                columns: Columns::One,
                encoding: if unicode {
                    Encoding::Unicode([64, 0])
                } else {
                    Encoding::Sbcs(64)
                },
            },
            ledger,
        )?;
        at += 1;
    }
    while at < end {
        let (ch, columns, bytes) = if wide {
            ('\u{3000}', Columns::Two, [64, 64])
        } else if zero {
            ('0', Columns::One, [240, 0])
        } else {
            (' ', Columns::One, [64, 0])
        };
        let encoding = if unicode {
            Encoding::Unicode(bytes)
        } else if wide {
            Encoding::Dbcs(bytes)
        } else {
            Encoding::Sbcs(bytes[0])
        };
        super::edit::put_prepared(
            buffer,
            at,
            Prepared {
                input: ch,
                display: ch,
                columns,
                encoding,
            },
            ledger,
        )?;
        at += columns.count();
    }
    Ok(())
}
/// Right adjustment moves whole glyph payload/roles, leaves NLS fixed, and never sets MDT itself (F81–F85/D37–D38).
fn right_adjust(
    frame: &mut Frame,
    id: usize,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<super::edit::Outcome, DisplayError> {
    use super::edit::{self, Outcome};
    use crate::screen::field::DbcsType;
    let field = frame.fields[id];
    let signed = field.spec.ffw.shift() == Shift::SignedNumeric;
    if field.spec.dbcs == DbcsType::Open
        || !(signed
            || field.spec.ffw.right_adjust_zero_fill()
            || field.spec.ffw.right_adjust_blank_fill())
    {
        return Ok(Outcome::Accepted { completion: None });
    }
    let mut data = match edit::data_span(frame, id, ledger)? {
        Ok(span) => span,
        Err(code) => return Ok(Outcome::Operator { code, cursor: None }),
    };
    if signed {
        data.end = data.end.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
    }
    if data.start >= data.end {
        return Ok(Outcome::Accepted { completion: None });
    }
    let mut tail = data.end;
    while tail > data.start {
        let span = edit::glyph_span(frame, tail - 1, ledger)?;
        if span.start < data.start || span.end > tail {
            return Ok(Outcome::Operator {
                code: 18,
                cursor: None,
            });
        }
        ledger.screen.charge(R::Work, span.end - span.start)?;
        if !frame.cells[span.start..span.end].iter().all(|cell| {
            cell.host == 0
                && matches!(
                    cell.translated,
                    super::super::frame::Translated::Scalar('\0')
                        | super::super::frame::Translated::WireUnit(0)
                )
        }) {
            break;
        }
        tail = span.start;
    }
    let amount = data.end - tail;
    if amount == 0 {
        return Ok(Outcome::Accepted { completion: None });
    }
    // D37: a received Four may begin before this field; moving only its low pair would split the original glyph.
    let first = edit::glyph_span(frame, data.start, ledger)?;
    if first.start != data.start || first.end > data.end {
        return Ok(Outcome::Operator {
            code: 18,
            cursor: None,
        });
    }
    let wide = matches!(field.spec.dbcs, DbcsType::Only | DbcsType::Pure)
        || (field.spec.dbcs == DbcsType::Either && field.either_active);
    if wide
        && !amount.is_multiple_of(2)
        && !(field.spec.dbcs == DbcsType::Pure && field.spec.unicode.is_some())
    {
        return Ok(Outcome::Operator {
            code: 18,
            cursor: None,
        });
    }
    let declared_end = field
        .spec
        .start
        .checked_add(field.spec.len)
        .ok_or(DisplayError::InvalidFrame)?;
    let mut buffer = edit::Buffer::new(frame, field.spec.start, declared_end, limits, ledger)?;
    buffer.right(data.start, amount, data.end, ledger)?;
    filler(
        &mut buffer,
        data.start,
        data.start + amount,
        wide,
        field.spec.ffw.right_adjust_zero_fill(),
        field.spec.unicode.is_some(),
        ledger,
    )?;
    if field.spec.unicode.is_some() {
        let proposed = super::super::field::effective_input_len_from(
            &field.spec,
            |at| {
                at.checked_sub(buffer.start)
                    .and_then(|i| buffer.cells.get(i))
                    .map(|c| c.translated)
            },
            ledger,
        )?;
        if !edit::return_fits(
            &buffer,
            &field.spec,
            data.start,
            if wide && amount.is_multiple_of(2) {
                '\u{3000}'
            } else {
                ' '
            },
            proposed.max(data.end - field.spec.start),
            ledger,
        )? {
            return Ok(Outcome::ReturnCapacity);
        }
    }
    edit::commit_unmodified(frame, buffer, limits, ledger)?;
    Ok(Outcome::Accepted { completion: None })
}
/// Sign updates use canonical payload cells without repairing MDT or altering the caller's field-completion flags.
fn sign(
    frame: &mut Frame,
    id: usize,
    minus: bool,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<super::edit::Outcome, DisplayError> {
    use super::edit;
    let field = frame.fields[id];
    let end =
        field.spec.start + super::super::field::effective_input_len(frame, &field.spec, ledger)?;
    let at = end.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
    // The source ignores a bypass refusal in the signed no-MDT erase helper; do not turn it into a new operator notification.
    if field.spec.ffw.bypass() && !minus {
        return Ok(edit::Outcome::Accepted { completion: None });
    }
    let span = edit::glyph_span(frame, at, ledger)?;
    if span.start != at || span.end != at + 1 {
        return Ok(edit::Outcome::Operator {
            code: 18,
            cursor: None,
        });
    }
    let mut buffer = edit::Buffer::new(
        frame,
        field.spec.start,
        field.spec.start + field.spec.len,
        limits,
        ledger,
    )?;
    if minus && field.spec.ffw.shift() == Shift::SignedNumeric {
        let encoding = if field.spec.unicode.is_some() {
            super::character::Encoding::Unicode([96, 0])
        } else {
            super::character::Encoding::Sbcs(96)
        };
        edit::put_prepared(
            &mut buffer,
            at,
            super::character::Prepared {
                input: '-',
                display: '-',
                columns: crate::screen::model::Columns::One,
                encoding,
            },
            ledger,
        )?;
    } else if minus {
        let byte = (buffer.cells[at - buffer.start].host & 15) | 208;
        ledger.screen.charge(R::Work, 1)?;
        let ch = super::super::text::byte_text(ccsid, byte)?;
        let encoding = if field.spec.unicode.is_some() {
            super::character::Encoding::Unicode([byte, 0])
        } else {
            super::character::Encoding::Sbcs(byte)
        };
        edit::put_prepared(
            &mut buffer,
            at,
            super::character::Prepared {
                input: ch,
                display: ch,
                columns: crate::screen::model::Columns::One,
                encoding,
            },
            ledger,
        )?;
    } else {
        buffer.clear(at, at + 1, ledger)?;
    }
    if minus && field.spec.unicode.is_some() {
        let proposed = super::super::field::effective_input_len_from(
            &field.spec,
            |at| {
                at.checked_sub(buffer.start)
                    .and_then(|i| buffer.cells.get(i))
                    .map(|c| c.translated)
            },
            ledger,
        )?;
        if !edit::return_fits(
            &buffer,
            &field.spec,
            at,
            if field.spec.ffw.shift() == Shift::SignedNumeric {
                '-'
            } else {
                super::super::text::byte_text(ccsid, buffer.cells[at - buffer.start].host)?
            },
            proposed.max(end - field.spec.start),
            ledger,
        )? {
            return Ok(edit::Outcome::ReturnCapacity);
        }
    }
    edit::commit_unmodified(frame, buffer, limits, ledger)?;
    Ok(edit::Outcome::Accepted { completion: None })
}
/// Explicit completion checks precede EOF mutation; accepted EOF/right-adjust remain in the candidate on a later domain refusal (D35).
pub(super) fn finish(
    frame: &mut Frame,
    kind: Finish,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<super::edit::Outcome, DisplayError> {
    use super::edit::{self, Outcome};
    use crate::screen::field::{ContinuedSegment, DbcsType};
    let Some((id, _)) = edit::field_at(frame, frame.controls.cursor, ledger)? else {
        return Ok(Outcome::Operator {
            code: 5,
            cursor: None,
        });
    };
    let field = frame.fields[id];
    let cursor = frame.controls.cursor;
    let code = if field.spec.ffw.shift() == Shift::Io {
        Some(4)
    } else if field.spec.ffw.mandatory_enter()
        && (cursor == field.spec.start || !field.spec.ffw.modified())
    {
        Some(33)
    } else if !(field.spec.ffw.shift() == Shift::SignedNumeric && field.spec.ffw.mandatory_fill())
        && cursor != field.spec.start
        && !mandatory_fill(frame, id, ledger)?
    {
        Some(20)
    } else if kind == Finish::Minus
        && (field.spec.continued != ContinuedSegment::None
            || !matches!(
                field.spec.ffw.shift(),
                Shift::SignedNumeric | Shift::NumericOnly
            ))
    {
        Some(22)
    } else if kind == Finish::Exit
        && (field.spec.dbcs == DbcsType::Only
            || (field.spec.dbcs == DbcsType::Either && frame.cells[field.spec.start].host == 14))
        && matches!(frame.cells[cursor].host, 14 | 15)
    {
        Some(101)
    } else {
        None
    };
    if let Some(code) = code {
        // F92: explicit fill rejection returns to the field start, skipping only an actual DBCS shift-out role.
        let cursor = if code == 20 {
            let skip = crate::terminal_type::is_dbcs_ccsid(ccsid)
                && frame.cells[field.spec.start].dbcs == super::super::frame::DbcsRole::ShiftOut;
            let target = field
                .spec
                .start
                .checked_add(usize::from(skip))
                .ok_or(DisplayError::InvalidAddress { offset: 0 })?;
            if target >= frame.cells.len() {
                return Err(DisplayError::InvalidAddress { offset: 0 });
            }
            frame.controls.cursor = target;
            Some(target)
        } else {
            None
        };
        return Ok(Outcome::Operator { code, cursor });
    }
    if !frame.controls.field_exited {
        match edit::erase(frame, edit::Erase::Eof, limits, ledger)? {
            Outcome::Accepted { .. } => (),
            Outcome::Operator { .. } => {
                return Ok(Outcome::Operator {
                    code: 5,
                    cursor: None,
                });
            }
            outcome => return Ok(outcome),
        }
    }
    if !frame.fields[id].exit_ready {
        let outcome = right_adjust(frame, id, limits, ledger)?;
        if !matches!(outcome, Outcome::Accepted { .. }) {
            return Ok(outcome);
        }
        if frame.fields[id].spec.ffw.requires_exit() {
            frame.fields[id].exit_ready = true;
        }
        frame.controls.field_exited = true;
    }
    if field.spec.ffw.shift() == Shift::SignedNumeric {
        if kind == Finish::Minus {
            let outcome = sign(frame, id, true, ccsid, limits, ledger)?;
            if !matches!(outcome, Outcome::Accepted { .. }) {
                return Ok(outcome);
            }
        } else if frame.controls.field_exited {
            let outcome = sign(frame, id, false, ccsid, limits, ledger)?;
            if !matches!(outcome, Outcome::Accepted { .. }) {
                return Ok(outcome);
            }
        }
    } else if kind == Finish::Minus {
        let outcome = sign(frame, id, true, ccsid, limits, ledger)?;
        if !matches!(outcome, Outcome::Accepted { .. }) {
            return Ok(outcome);
        }
    }
    Ok(Outcome::Accepted {
        completion: Some(id),
    })
}

/// Dedicated Dup/FM are host controls, not user characters passed through ordinary character-class/codec gates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Control {
    Dup,
    FieldMark,
}
/// Dedicated control output uses one canonical semantic/role producer; wide host1C1C/1E1E display as FF0A/FF1B (F83–F84).
pub(super) fn put_control(
    buffer: &mut super::edit::Buffer,
    at: usize,
    kind: Control,
    wide: bool,
    unicode: bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use super::character::{Encoding, Prepared};
    use crate::screen::model::Columns;
    let byte = if kind == Control::Dup { 28 } else { 30 };
    let ch = match (kind, wide) {
        (Control::Dup, true) => '\u{ff0a}',
        (Control::FieldMark, true) => '\u{ff1b}',
        (Control::Dup, false) => '*',
        _ => ';',
    };
    let bytes = [byte, if wide { byte } else { 0 }];
    let encoding = if unicode {
        Encoding::Unicode(bytes)
    } else if wide {
        Encoding::Dbcs(bytes)
    } else {
        Encoding::Sbcs(byte)
    };
    super::edit::put_prepared(
        buffer,
        at,
        Prepared {
            input: ch,
            display: ch,
            columns: if wide { Columns::Two } else { Columns::One },
            encoding,
        },
        ledger,
    )
}
/// Control plans are bounded before commit; malformed or half-glyph boundaries cannot silently consume an adjacent scalar.
pub(super) fn control(
    frame: &mut Frame,
    kind: Control,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<super::edit::Outcome, DisplayError> {
    use super::edit::{self, Outcome};
    use crate::screen::field::{ContinuedSegment, DbcsType};
    let Some((id, _)) = edit::field_at(frame, frame.controls.cursor, ledger)? else {
        return Ok(Outcome::Operator {
            code: 5,
            cursor: None,
        });
    };
    let field = frame.fields[id];
    let original = frame.controls.cursor;
    let open_start = field.spec.start + usize::from(frame.cells[field.spec.start].host == 14);
    if !field.spec.ffw.dup_enabled()
        || (field.spec.dbcs == DbcsType::Open && original != open_start)
    {
        return Ok(Outcome::Operator {
            code: 25,
            cursor: None,
        });
    }
    let wide = matches!(field.spec.dbcs, DbcsType::Only | DbcsType::Pure)
        || (field.spec.dbcs == DbcsType::Either && field.either_active);
    if wide
        && kind == Control::FieldMark
        && original + 1 == field.spec.start + field.spec.len
        && frame.cells[original].host == 15
        && let Some(successor) = super::super::continued::next_member(&frame.fields, id, ledger)?
    {
        return field_mark_after_shift(frame, id, successor, limits, ledger);
    }
    let data = match edit::data_span(frame, id, ledger)? {
        Ok(span) => span,
        Err(code) => return Ok(Outcome::Operator { code, cursor: None }),
    };
    let width = if wide { 2 } else { 1 };
    // Open validates its caret at open_start but Source writes controls at the declaration start (F94).
    let write_at = if field.spec.dbcs == DbcsType::Open {
        field.spec.start
    } else {
        original
    };
    let old = edit::glyph_span(frame, write_at, ledger)?;
    let start = old.start;
    if start < data.start || start >= data.end || old.end > data.end {
        return Ok(Outcome::Operator {
            code: 18,
            cursor: None,
        });
    }
    let declared_end = field
        .spec
        .start
        .checked_add(field.spec.len)
        .ok_or(DisplayError::InvalidFrame)?;
    let structural = field.spec.dbcs == DbcsType::Only
        || (field.spec.dbcs == DbcsType::Either && field.either_active);
    let dynamic_dup = kind == Control::Dup && field.spec.unicode.is_some() && !structural;
    let old_tail = if dynamic_dup {
        edit::glyph_span(frame, data.end - 1, ledger)?
            .end
            .max(data.end)
    } else {
        data.end
    };
    if old_tail > declared_end {
        return Ok(Outcome::Operator {
            code: 18,
            cursor: None,
        });
    }
    // Fill the bounded candidate prospectively, then let the same Unicode owner derive the extent under the new control width.
    let mut end = if dynamic_dup {
        declared_end
    } else if kind == Control::Dup {
        data.end
    } else {
        start + width
    };
    if wide && !(end - start).is_multiple_of(2) {
        end = end.checked_add(1).ok_or(DisplayError::InvalidFrame)?;
    }
    if end > declared_end
        || (end > data.end
            && !dynamic_dup
            && !(field.spec.dbcs == DbcsType::Pure && field.spec.unicode.is_some()))
        || (structural && end > data.end)
    {
        return Ok(Outcome::Operator {
            code: 18,
            cursor: None,
        });
    }
    let last = edit::glyph_span(frame, end - 1, ledger)?;
    let whole_replacement =
        kind == Control::FieldMark && last == old && old.start == start && old.end <= data.end;
    if !dynamic_dup && ((last.end > end && !whole_replacement) || last.start < start) {
        return Ok(Outcome::Operator {
            code: 18,
            cursor: None,
        });
    }
    let mut buffer = edit::Buffer::new(frame, field.spec.start, declared_end, limits, ledger)?;
    if kind == Control::FieldMark && old.end > start + width {
        if field.spec.unicode.is_some() && !structural {
            buffer.left(start + width, old.end, data.end.max(old.end), ledger)?;
        } else {
            buffer.clear(old.start, old.end, ledger)?;
        }
    }
    let mut at = start;
    while at < end {
        put_control(
            &mut buffer,
            at,
            kind,
            wide,
            field.spec.unicode.is_some(),
            ledger,
        )?;
        at += width;
    }
    if dynamic_dup {
        let length = super::super::field::effective_input_len_from(
            &field.spec,
            |at| {
                at.checked_sub(buffer.start)
                    .and_then(|i| buffer.cells.get(i))
                    .map(|c| c.translated)
            },
            ledger,
        )?;
        let final_end = field
            .spec
            .start
            .checked_add(length)
            .ok_or(DisplayError::InvalidFrame)?;
        if final_end < start
            || final_end > declared_end
            || !(final_end - start).is_multiple_of(width)
        {
            return Ok(Outcome::Operator {
                code: 18,
                cursor: None,
            });
        }
        let frontier = old_tail.max(final_end);
        if frontier > start && edit::glyph_span(frame, frontier - 1, ledger)?.end > frontier {
            return Ok(Outcome::Operator {
                code: 18,
                cursor: None,
            });
        }
        // User Dup replaces its old input tail. Discard prospective writes beyond both actual owners, preserving unrelated declared suffix values.
        ledger.screen.charge(R::Work, declared_end - frontier)?;
        buffer.cells[frontier - buffer.start..]
            .copy_from_slice(&frame.cells[frontier..declared_end]);
        if final_end < old_tail {
            buffer.clear(final_end, old_tail, ledger)?;
        }
        end = final_end;
    }
    if field.spec.unicode.is_some() {
        let proposed = super::super::field::effective_input_len_from(
            &field.spec,
            |at| {
                at.checked_sub(buffer.start)
                    .and_then(|i| buffer.cells.get(i))
                    .map(|c| c.translated)
            },
            ledger,
        )?;
        let ch = match (kind, wide) {
            (Control::Dup, true) => '\u{ff0a}',
            (Control::FieldMark, true) => '\u{ff1b}',
            (Control::Dup, false) => '*',
            _ => ';',
        };
        if !edit::return_fits(
            &buffer,
            &field.spec,
            start,
            ch,
            proposed
                .max(data.end - field.spec.start)
                .max(end - field.spec.start),
            ledger,
        )? {
            return Ok(Outcome::ReturnCapacity);
        }
    }
    if kind == Control::Dup && !wide && field.spec.continued != ContinuedSegment::None {
        match edit::commit_dup_suffix(frame, id, buffer, ledger) {
            Ok(()) => {}
            Err(DisplayError::ReplyCapacity) => return Ok(Outcome::ReturnCapacity),
            Err(error) => return Err(error),
        }
    } else {
        edit::commit_unmodified(frame, buffer, limits, ledger)?;
    }
    edit::modified(frame, id, ledger)?;
    frame.controls.cursor = if kind == Control::FieldMark && field.spec.dbcs == DbcsType::Open {
        original.checked_add(1).ok_or(DisplayError::InvalidFrame)?
    } else {
        end
    };
    let completed = kind == Control::Dup || frame.controls.cursor >= data.end;
    if completed && !field.spec.ffw.auto_enter() {
        frame.fields[id].exit_ready = true;
    }
    Ok(Outcome::Accepted {
        completion: completed.then_some(id),
    })
}

/// A Field Mark on a trailing SI can place a complete control pair in the next declared member.
fn field_mark_after_shift(
    frame: &mut Frame,
    origin: usize,
    successor: usize,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<super::edit::Outcome, DisplayError> {
    use super::edit::{self, Outcome};
    use crate::screen::field::DbcsType;

    let target = frame.fields[successor];
    let wide = matches!(target.spec.dbcs, DbcsType::Only | DbcsType::Pure)
        || (target.spec.dbcs == DbcsType::Either && target.either_active);
    if target.spec.ffw.bypass() || !wide {
        return Ok(Outcome::Operator {
            code: 5,
            cursor: None,
        });
    }
    let span = match edit::data_span(frame, successor, ledger)? {
        Ok(span) => span,
        Err(code) => return Ok(Outcome::Operator { code, cursor: None }),
    };
    let at = span.start;
    let end = at + 2;
    if end > span.end || edit::glyph_span(frame, end - 1, ledger)?.end > end {
        return Ok(Outcome::Operator {
            code: 18,
            cursor: None,
        });
    }
    let mut buffer = edit::Buffer::new(
        frame,
        target.spec.start,
        target.spec.start + target.spec.len,
        limits,
        ledger,
    )?;
    put_control(
        &mut buffer,
        at,
        Control::FieldMark,
        true,
        target.spec.unicode.is_some(),
        ledger,
    )?;
    if target.spec.unicode.is_some()
        && !edit::return_fits(
            &buffer,
            &target.spec,
            at,
            '\u{ff1b}',
            span.end - target.spec.start,
            ledger,
        )?
    {
        return Ok(Outcome::ReturnCapacity);
    }
    edit::commit_unmodified(frame, buffer, limits, ledger)?;
    edit::modified(frame, successor, ledger)?;
    frame.controls.cursor = end;
    let crossed = end >= frame.fields[origin].spec.start + frame.fields[origin].spec.len;
    if crossed && !frame.fields[origin].spec.ffw.auto_enter() {
        frame.fields[origin].exit_ready = true;
    }
    Ok(Outcome::Accepted {
        completion: crossed.then_some(origin),
    })
}
