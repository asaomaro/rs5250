//! ACS PS5250::inputChar/insertChar/processDeleteChar/eraseField/eraseEOF facts, 20261115-native-display-input F61–F69/D30–D31.
//! Each plan describes only the touched SO/SI neighborhood; unrelated runs are never reserialized.
use super::*;
pub(super) mod continued;
pub(super) mod fixed;
/// Classification is supplied by the measured role predicate, independently of glyph width or host-byte guesses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    Sbcs,
    So,
    Si,
    Lead,
}
/// Stack-only patches carry structural identities, never user values or copied field text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Patch {
    Shift(u8),
    Space,
    Character,
}
/// Reservation, overwrite sequence and cursor advance are distinct: a retained SI can require an extra write without extra room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Insertion {
    reserve: usize,
    patches: [Option<Patch>; 5],
    advance: usize,
}
/// The source's Pure/Unicode priority precedes Open role rewriting; this decision does not mutate the candidate field.
fn insertion(wide: bool, pure: bool, unicode: bool, position: Position) -> Insertion {
    use Patch::{Character as C, Shift as S};
    use Position::{Lead, Sbcs, Si, So};
    if wide && (pure || unicode) {
        return Insertion {
            reserve: 2,
            patches: [Some(C), None, None, None, None],
            advance: 2,
        };
    }
    match (wide, position) {
        (true, Sbcs) => Insertion {
            reserve: 4,
            patches: [Some(S(14)), Some(C), Some(S(15)), None, None],
            advance: 3,
        },
        (true, So) => Insertion {
            reserve: 2,
            patches: [Some(S(14)), Some(C), None, None, None],
            advance: 3,
        },
        (true, Si | Lead) => Insertion {
            reserve: 2,
            patches: [Some(C), None, None, None, None],
            advance: 2,
        },
        (false, Sbcs | So) => Insertion {
            reserve: 1,
            patches: [Some(C), None, None, None, None],
            advance: 1,
        },
        (false, Si) => Insertion {
            reserve: 1,
            patches: [Some(S(15)), Some(C), None, None, None],
            advance: 2,
        },
        (false, Lead) => Insertion {
            reserve: 3,
            patches: [Some(S(15)), Some(C), Some(S(14)), None, None],
            advance: 2,
        },
    }
}

/// Every typed rejection leaves the live field untouched; only this small metadata is returned to the future notifier.
fn reject(code: u8) -> Outcome {
    Outcome::Operator { code, cursor: None }
}
/// Small fixed patch arrays keep plan ownership on the stack and make maximum local writes explicit.
fn layout(advance: usize, patches: &[Patch]) -> Insertion {
    let mut result = Insertion {
        reserve: 0,
        patches: [None; 5],
        advance,
    };
    for (index, &patch) in patches.iter().enumerate() {
        result.patches[index] = Some(patch);
    }
    result
}
/// Actual received shift roles route inline SOSI independently of FCW82 metadata; Unicode fallback bytes without roles are not controls.
pub(super) fn has_inline(
    frame: &Frame,
    id: usize,
    end: usize,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    use super::super::super::frame::DbcsRole;
    let start = frame.fields[id].spec.start;
    ledger.screen.charge(R::Work, end - start)?;
    Ok(frame.cells[start..end].iter().any(|cell| {
        matches!(
            (cell.host, cell.dbcs),
            (14, DbcsRole::ShiftOut) | (15, DbcsRole::ShiftIn)
        )
    }))
}
/// Host SO/SI and physical field format are tested independently of the display glyph's Unicode width.
fn classify_position(
    buffer: &Buffer,
    at: usize,
    end: usize,
    ledger: &mut Ledger,
) -> Result<Option<Position>, DisplayError> {
    use super::super::super::frame::DbcsRole;
    ledger.screen.charge(R::Work, 32)?;
    if at >= end {
        return Ok(None);
    }
    let Some(index) = at.checked_sub(buffer.start) else {
        return Ok(None);
    };
    let Some(cell) = buffer.cells.get(index) else {
        return Ok(None);
    };
    if cell.field_attribute || cell.input_mdt {
        return Ok(None);
    }
    if cell.host == 14 && cell.dbcs == DbcsRole::ShiftOut {
        return Ok(Some(Position::So));
    }
    if cell.host == 15 && cell.dbcs == DbcsRole::ShiftIn {
        return Ok(Some(Position::Si));
    }
    if pair_cells(&buffer.cells, index) {
        return Ok(Some(Position::Lead));
    }
    if matches!(cell.dbcs, DbcsRole::Lead | DbcsRole::Trail) {
        return Ok(None);
    }
    Ok(Some(Position::Sbcs))
}
/// Only a bounded prefix is inspected; unrelated SO/SI runs never enter an encoded plan or get normalized.
fn prefix(
    buffer: &Buffer,
    at: usize,
    end: usize,
    ledger: &mut Ledger,
) -> Result<[u8; 5], DisplayError> {
    let mut result = [0; 5];
    let mut at = at;
    for token in &mut result {
        let Some(kind) = classify_position(buffer, at, end, ledger)? else {
            break;
        };
        *token = match kind {
            Position::Sbcs => b'S',
            Position::So => b'O',
            Position::Si => b'I',
            Position::Lead => b'D',
        };
        at += if kind == Position::Lead { 2 } else { 1 };
    }
    Ok(result)
}
/// Match measured local rewrites in specificity order; a missing suffix is a fixed fit rejection, never an unchecked read.
fn overwrite(wide: bool, tokens: [u8; 5]) -> Option<Insertion> {
    use Patch::{Character as C, Shift as S, Space as B};
    if wide {
        if tokens.starts_with(b"SSSOI") {
            return Some(layout(3, &[S(14), C, S(15), B]));
        }
        if tokens.starts_with(b"SSSOD") {
            return Some(layout(3, &[S(14), C, S(15), B, S(14)]));
        }
        if tokens.starts_with(b"SSSS") {
            return Some(layout(3, &[S(14), C, S(15)]));
        }
        if tokens.starts_with(b"SSO") {
            return Some(layout(3, &[S(14), C]));
        }
        if tokens.starts_with(b"SOIOI") {
            return Some(layout(3, &[S(14), C, S(15), B]));
        }
        if tokens.starts_with(b"SOIOD") {
            return Some(layout(3, &[S(14), C, S(15), B, S(14)]));
        }
        if tokens.starts_with(b"SOIS") {
            return Some(layout(3, &[S(14), C, S(15)]));
        }
        if tokens.starts_with(b"SODI") {
            return Some(layout(3, &[S(14), C, S(15), B]));
        }
        if tokens.starts_with(b"SODD") {
            return Some(layout(3, &[S(14), C, S(15), B, S(14)]));
        }
        if tokens.starts_with(b"OISOI") {
            return Some(layout(3, &[S(14), C, S(15), B]));
        }
        if tokens.starts_with(b"OISOD") {
            return Some(layout(3, &[S(14), C, S(15), B, S(14)]));
        }
        if tokens.starts_with(b"OISS") {
            return Some(layout(3, &[S(14), C, S(15)]));
        }
        if tokens.starts_with(b"OIO") {
            return Some(layout(3, &[S(14), C]));
        }
        if tokens.starts_with(b"OD") {
            return Some(layout(3, &[S(14), C]));
        }
        if tokens.starts_with(b"ISOI") {
            return Some(layout(2, &[C, S(15), B]));
        }
        if tokens.starts_with(b"ISOD") {
            return Some(layout(2, &[C, S(15), B, S(14)]));
        }
        if tokens.starts_with(b"ISS") {
            return Some(layout(2, &[C, S(15)]));
        }
        if tokens.starts_with(b"IO") {
            return Some(layout(2, &[C]));
        }
        if tokens.starts_with(b"D") {
            return Some(layout(2, &[C]));
        }
    } else {
        if tokens.starts_with(b"S") {
            return Some(layout(1, &[C]));
        }
        if tokens.starts_with(b"OI") {
            return Some(layout(1, &[C, B]));
        }
        if tokens.starts_with(b"OD") {
            return Some(layout(1, &[C, B, S(14)]));
        }
        if tokens.starts_with(b"IOI") {
            return Some(layout(2, &[S(15), C, B]));
        }
        if tokens.starts_with(b"IOD") {
            return Some(layout(2, &[S(15), C, B, S(14)]));
        }
        if tokens.starts_with(b"IS") {
            return Some(layout(2, &[S(15), C]));
        }
        if tokens.starts_with(b"DI") {
            return Some(layout(2, &[S(15), C, B]));
        }
        if tokens.starts_with(b"DD") {
            return Some(layout(2, &[S(15), C, B, S(14)]));
        }
    }
    None
}
/// The end marker must belong to the structural run beginning at the field start, not a later incidental Open run.
fn structural_bounds(
    buffer: &Buffer,
    end: usize,
    ledger: &mut Ledger,
) -> Result<Option<Span>, DisplayError> {
    let start = buffer.start;
    let Some(first) = buffer.cells.first() else {
        return Ok(None);
    };
    if first.host != 14 {
        return Ok(None);
    }
    let mut at = start + 1;
    while at < end {
        ledger.screen.charge(R::Work, 1)?;
        match buffer.cells[at - start].host {
            15 => {
                return Ok(Some(Span {
                    start: start + 1,
                    end: at,
                }));
            }
            14 => return Ok(None),
            _ => at += 1,
        }
    }
    Ok(None)
}
/// Structural controls use the input writer's roles while retaining NLS at the destination physical position.
fn structural(
    buffer: &mut Buffer,
    at: usize,
    byte: u8,
    unicode: bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use super::super::super::frame::{DbcsRole, Translated, UnicodeRole};
    let range = buffer.range(at, at + 1)?;
    ledger.screen.charge(R::Work, 1)?;
    let old = buffer.cells[range.start];
    let mut cell = null_cell(old);
    cell.host = byte;
    cell.scrollbar = None;
    cell.translated = Translated::Scalar(' ');
    cell.dbcs = if byte == 14 {
        DbcsRole::ShiftOut
    } else {
        DbcsRole::ShiftIn
    };
    cell.unicode = unicode.then_some(UnicodeRole::One);
    buffer.cells[range.start] = cell;
    Ok(())
}
/// Open's written filler is an actual ASCII space, not a tail Null and not field-space-to-DBCS conversion.
fn space(
    buffer: &mut Buffer,
    at: usize,
    unicode: bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use super::super::super::frame::{Translated, UnicodeRole};
    let range = buffer.range(at, at + 1)?;
    ledger.screen.charge(R::Work, 1)?;
    let mut cell = null_cell(buffer.cells[range.start]);
    cell.host = 64;
    cell.scrollbar = None;
    cell.translated = Translated::Scalar(' ');
    cell.unicode = unicode.then_some(UnicodeRole::One);
    buffer.cells[range.start] = cell;
    Ok(())
}
/// Erased DBCS payload retains complete Null pairs; an odd final placeholder cannot masquerade as half a character.
fn null_pairs(buffer: &mut Buffer, span: Span, ledger: &mut Ledger) -> Result<(), DisplayError> {
    use super::super::super::frame::DbcsRole;
    buffer.clear(span.start, span.end, ledger)?;
    ledger.screen.charge(R::Work, span.end - span.start)?;
    for (at, cell) in buffer.cells[span.start - buffer.start..span.end - buffer.start]
        .iter_mut()
        .enumerate()
    {
        cell.dbcs = if at + 1 == span.end - span.start && at % 2 == 0 {
            DbcsRole::Broken
        } else if at % 2 == 0 {
            DbcsRole::Lead
        } else {
            DbcsRole::Trail
        };
    }
    Ok(())
}
/// No payload allocation occurs until the complete patch span is checked against the bounded field owner.
fn patch_end(at: usize, plan: Insertion, columns: Columns) -> Option<usize> {
    plan.patches.iter().flatten().try_fold(at, |end, patch| {
        end.checked_add(if *patch == Patch::Character {
            columns.count()
        } else {
            1
        })
    })
}
/// Emit an already-bounded stack patch into the private candidate; any later failure still discards the whole buffer.
fn apply_patch(
    buffer: &mut Buffer,
    at: usize,
    plan: Insertion,
    value: super::super::character::Prepared,
    unicode: bool,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    let mut at = at;
    let mut edited = None;
    for patch in plan.patches.into_iter().flatten() {
        match patch {
            Patch::Character => {
                edited = Some(at);
                put_prepared(buffer, at, value, ledger)?;
                at += value.columns.count();
            }
            Patch::Shift(byte) => {
                structural(buffer, at, byte, unicode, ledger)?;
                at += 1;
            }
            Patch::Space => {
                space(buffer, at, unicode, ledger)?;
                at += 1;
            }
        }
    }
    edited.ok_or(DisplayError::InvalidFrame)
}

/// Source's DBC00 predicate needs a closing SI before another SO; no unbounded or whole-field normalization is performed.
fn closes_before_so(
    buffer: &Buffer,
    at: usize,
    end: usize,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    let mut at = at;
    while at < end {
        ledger.screen.charge(R::Work, 1)?;
        match buffer.cells[at - buffer.start].host {
            15 => return Ok(true),
            14 => return Ok(false),
            _ => at += 1,
        }
    }
    Ok(false)
}
/// Build an Either activation only inside the candidate, so any later class/fit/encoding failure retains the original field.
fn activate(
    buffer: &mut Buffer,
    end: usize,
    unicode: bool,
    ledger: &mut Ledger,
) -> Result<Span, DisplayError> {
    if end < buffer.start + 4 {
        return Err(DisplayError::InvalidFrame);
    }
    buffer.clear(buffer.start, end, ledger)?;
    structural(buffer, buffer.start, 14, unicode, ledger)?;
    structural(buffer, end - 1, 15, unicode, ledger)?;
    let span = Span {
        start: buffer.start + 1,
        end: end - 1,
    };
    null_pairs(buffer, span, ledger)?;
    Ok(span)
}
/// Either changes mode only at the dedicated start positions, before inserting into a field.
pub(super) fn either_switch(
    field: super::super::super::frame::FrameField,
    position: usize,
    wide: bool,
) -> Result<Option<bool>, u8> {
    if field.spec.dbcs != crate::screen::field::DbcsType::Either {
        return Ok(None);
    }
    if !field.either_active && wide {
        return (position == field.spec.start)
            .then_some(Some(true))
            .ok_or(97);
    }
    if field.either_active && !wide {
        return (position == field.spec.start + 1)
            .then_some(Some(false))
            .ok_or(96);
    }
    Ok(None)
}

/// Exact local field editing returns None only for enforced Unicode's ordinary glyph branch already owned by the T5 kernel.
pub(super) fn character(
    frame: &mut Frame,
    id: usize,
    end: usize,
    ch: char,
    ccsid: u32,
    limits: &super::super::super::limits::DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Option<Outcome>, DisplayError> {
    use crate::screen::field::{ContinuedSegment, DbcsType};
    let field = frame.fields[id];
    let unicode = field.spec.unicode.is_some();
    let pure = field.spec.dbcs == DbcsType::Pure;
    let only = field.spec.dbcs == DbcsType::Only;
    let either = field.spec.dbcs == DbcsType::Either;
    let original = frame.controls.cursor;
    let value = super::super::character::classify(ch, &field, ccsid, ledger)?;
    let wide = value.columns == Columns::Two;
    if !wide && (only || pure) {
        return Ok(Some(reject(96)));
    }
    let switch = match either_switch(field, original, wide) {
        Ok(switch) => switch,
        Err(code) => return Ok(Some(reject(code))),
    };
    if let Some(code) = character_gate(&field.spec, original, end, &value, ledger)? {
        return Ok(Some(reject(code)));
    }
    let full = end.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
    let continued = field.spec.continued != ContinuedSegment::None;
    let successor = if unicode {
        None
    } else {
        crate::datastream::continued::next_member(&frame.fields, id, ledger)?
    };
    if field.spec.ffw.requires_exit()
        && frame.controls.field_exited
        && successor.is_none()
        && (original == full
            || (!frame.controls.insert_mode && only && original == full.saturating_sub(2)))
    {
        return Ok(Some(reject(24)));
    }
    if continued && frame.controls.insert_mode && switch.is_none() {
        return Ok(Some(fixed::insert(frame, id, value, ledger)?));
    }
    if wide
        && original == full
        && (only || (either && field.either_active))
        && continued
        && frame.cells[original].host == 15
        && let Some(next) = successor
    {
        let spec = frame.fields[next].spec;
        let first = spec.start;
        if first + spec.len > frame.cells.len() {
            return Ok(Some(reject(5)));
        }
        let end = first + crate::datastream::field::effective_input_len(frame, &spec, ledger)?;
        let start = first + usize::from(frame.cells[first].host == 14);
        frame.controls.cursor = start;
        let result = character(frame, next, end, ch, ccsid, limits, ledger);
        if !matches!(result, Ok(Some(Outcome::Accepted { .. }))) {
            frame.controls.cursor = original;
        }
        return result;
    }
    if frame.controls.insert_mode && original == full {
        return Ok(Some(reject(18)));
    }
    if either && !field.either_active && !wide {
        return Ok(None);
    }
    // A valid short Unicode declaration can lack physical room for SO + a complete glyph + SI (D30/D33); this is fit refusal, not corrupt metadata.
    if switch == Some(true) && end - field.spec.start < 4 {
        return Ok(Some(reject(18)));
    }
    // Enforced Pure Unicode shares the native whole-glyph replacement/delta kernel; mode gates above still precede it.
    if pure && unicode {
        return Ok(None);
    }
    let declared_end = field
        .spec
        .start
        .checked_add(field.spec.len)
        .ok_or(DisplayError::InvalidFrame)?;
    let mut buffer = Buffer::new(frame, field.spec.start, declared_end, limits, ledger)?;
    let mut position = original;
    let mut active = field.either_active;
    let mut structural_span = None;
    match switch {
        Some(true) => {
            structural_span = Some(activate(&mut buffer, end, unicode, ledger)?);
            active = true;
            position = field.spec.start;
        }
        Some(false) => {
            buffer.clear(field.spec.start, end, ledger)?;
            active = false;
            position = field.spec.start;
        }
        None => (),
    }
    if unicode && (only || (either && active)) {
        let span = if let Some(span) = structural_span {
            Some(span)
        } else {
            structural_bounds(&buffer, declared_end, ledger)?
        };
        let Some(span) = span else {
            return Ok(Some(reject(101)));
        };
        structural_span = Some(span);
        if unicode
            && (position == field.spec.start && switch == Some(true)
                || only && position == field.spec.start)
        {
            position = span.start;
        }
        if unicode && (position < span.start || position >= span.end) {
            return Ok(Some(reject(18)));
        }
    }
    if position >= end {
        return Ok(Some(reject(5)));
    }
    // Trail edits close the current whole glyph; the malformed role case is rejected by position() below.
    if switch.is_none() {
        position = glyph_span(frame, position, ledger)?.start;
    }
    let Some(kind) = classify_position(&buffer, position, end, ledger)? else {
        return Ok(Some(reject(101)));
    }; // A received Four is indivisible even inside an Open run: the ordinary Unicode delta kernel closes both wire units.
    if unicode
        && structural_span.is_none()
        && switch.is_none()
        && glyph_span(frame, position, ledger)?.end - position == 4
    {
        return Ok(None);
    }

    if unicode
        && !pure
        && structural_span.is_none()
        && switch.is_none()
        && (kind == Position::Sbcs
            || (kind == Position::Lead && !closes_before_so(&buffer, position, end, ledger)?))
    {
        return Ok(None);
    }
    // Ordinary Only/Either reserve the metadata-defined final slot, but overwrite follows the actual local run, even if shorter.
    let mut data_end = if !unicode && (only || (either && active)) {
        full
    } else {
        structural_span.map_or(end, |span| span.end)
    };
    let plan = if pure || (unicode && structural_span.is_some()) {
        if position + value.columns.count()
            > if pure && unicode {
                declared_end
            } else {
                data_end
            }
        {
            return Ok(Some(reject(18)));
        }
        let mut plan = layout(value.columns.count(), &[Patch::Character]);
        if frame.controls.insert_mode {
            plan.reserve = value.columns.count();
        }
        plan
    } else if frame.controls.insert_mode {
        insertion(wide, pure, unicode, kind)
    } else {
        ledger.screen.charge(R::Work, 128)?;
        let Some(plan) = overwrite(wide, prefix(&buffer, position, end, ledger)?) else {
            return Ok(Some(reject(if wide { 5 } else { 101 })));
        };
        plan
    };
    let Some(written_end) = patch_end(position, plan, value.columns) else {
        return Ok(Some(reject(18)));
    };
    if written_end
        > if pure && unicode {
            declared_end
        } else if unicode && structural_span.is_some() {
            data_end
        } else {
            end
        }
    {
        return Ok(Some(reject(if wide { 5 } else { 101 })));
    }
    if plan.reserve > 0 {
        let room = tail_room_in(&buffer, position, data_end, ledger)?;
        if room < plan.reserve {
            if !unicode || structural_span.is_some() || room == 0 || plan.reserve - room > 1 {
                return Ok(Some(reject(18)));
            }
            data_end = data_end
                .checked_add(plan.reserve - room)
                .ok_or(DisplayError::InvalidFrame)?;
            if data_end > declared_end {
                return Ok(Some(reject(18)));
            }
        }
        buffer.right(position, plan.reserve, data_end, ledger)?;
    }
    if unicode
        && !frame.controls.insert_mode
        && switch.is_none()
        && let Some(structural) = structural_span
    {
        let old = glyph_span(frame, position, ledger)?;
        if old.end - old.start > value.columns.count() {
            if old.start < structural.start
                || old.end > data_end
                || glyph_span(frame, data_end - 1, ledger)?.end > data_end
            {
                return Ok(Some(reject(18)));
            }
            let removed = old.end - old.start - value.columns.count();
            // Close the complete old Four, shift only interior glyphs, and fill the vacated tail without moving the actual SI (D7/D30).
            buffer.left(position + value.columns.count(), old.end, data_end, ledger)?;
            null_pairs(
                &mut buffer,
                Span {
                    start: data_end - removed,
                    end: data_end,
                },
                ledger,
            )?;
        }
    }
    if !unicode && !frame.controls.insert_mode && switch.is_none() {
        let old = glyph_span(frame, position, ledger)?;
        if old.end - old.start == 4 {
            if old.end > data_end {
                return Ok(Some(reject(18)));
            }
            // A physical fixed-width field still closes both received wire units; unused pair cells become complete Null format.
            buffer.clear(old.start, old.end, ledger)?;
            null_pairs(
                &mut buffer,
                Span {
                    start: old.start + 2,
                    end: old.end,
                },
                ledger,
            )?;
        }
    }
    let prepared = match super::super::character::encode(value, ledger) {
        Ok(value) => value,
        Err(DisplayError::Encoding) => return Ok(Some(Outcome::Encoding)),
        Err(error) => return Err(error),
    };
    let edited = apply_patch(&mut buffer, position, plan, prepared, unicode, ledger)?;
    let proposed = super::super::super::field::effective_input_len_from(
        &field.spec,
        |at| {
            at.checked_sub(buffer.start)
                .and_then(|i| buffer.cells.get(i))
                .map(|c| c.translated)
        },
        ledger,
    )?;
    if unicode
        && !return_fits(
            &buffer,
            &field.spec,
            edited,
            prepared.input,
            proposed
                .max(data_end - field.spec.start)
                .max(written_end - field.spec.start),
            ledger,
        )?
    {
        return Ok(Some(Outcome::ReturnCapacity));
    }
    let bounded_combined = unicode && structural_span.is_some();
    let mut next = position
        .checked_add(plan.advance)
        .ok_or(DisplayError::InvalidFrame)?;
    let following_fa = next
        .checked_add(1)
        .and_then(|n| frame.cells.get(n))
        .is_some_and(|cell| cell.field_attribute || cell.input_mdt);
    if next < declared_end && buffer.cells[next - buffer.start].host == 15 && following_fa {
        next = next.checked_add(1).ok_or(DisplayError::InvalidFrame)?;
    }
    let limit = field.spec.start + proposed - 1;
    let passed_shift_guard = continued
        && wide
        && (only || (either && active))
        && next == limit
        && buffer.cells[limit - buffer.start].host == 15;
    let mut completed = if bounded_combined {
        written_end >= data_end
    } else {
        next > limit || passed_shift_guard
    };
    let mut cursor = if bounded_combined && completed {
        data_end.checked_sub(2).ok_or(DisplayError::InvalidFrame)?
    } else if frame.controls.insert_mode {
        next
    } else if completed {
        if only && field.spec.ffw.requires_exit() {
            limit.saturating_sub(2)
        } else {
            limit
        }
    } else {
        next
    };
    if completed && let Some(successor) = successor {
        cursor = frame.fields[successor].spec.start;
        completed = false;
    }
    if cursor >= frame.cells.len() {
        return Ok(Some(reject(18)));
    }
    let result = commit_buffer(frame, id, buffer, cursor, completed, limits, ledger)?;
    if either {
        frame.fields[id].either_active = active;
    }
    Ok(Some(result))
}

/// Candidate tail room must observe a staged Either reset rather than the original field's SO/SI.
fn tail_room_in(
    buffer: &Buffer,
    start: usize,
    end: usize,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    let mut at = end;
    while at > start {
        let span = glyph_span_in(&buffer.cells, at - buffer.start - 1, ledger)?;
        let first = span.start + buffer.start;
        let last = span.end + buffer.start;
        if first < start || last > at {
            return Ok(end - at);
        }
        ledger.screen.charge(R::Work, span.end - span.start)?;
        if !buffer.cells[span.start..span.end]
            .iter()
            .copied()
            .all(empty_cell)
        {
            break;
        }
        at = first;
    }
    Ok(end - at)
}

/// Backspace's structural exceptions are independent of the eventual field; whole native glyphs take precedence over a trail cell.
pub(super) fn backspace_target(
    frame: &Frame,
    cursor: usize,
    ledger: &mut Ledger,
) -> Result<Result<usize, u8>, DisplayError> {
    let Some(previous) = cursor.checked_sub(1) else {
        return Ok(Err(5));
    };
    let span = glyph_span(frame, previous, ledger)?;
    if span.end - span.start > 1 {
        return Ok(Ok(span.start));
    }
    ledger.screen.charge(R::Work, 3)?;
    let shift = |at: usize| {
        frame
            .cells
            .get(at)
            .is_some_and(|cell| matches!(cell.host, 14 | 15))
    };
    if shift(cursor) && shift(previous) {
        return Ok(Ok(previous));
    }
    if shift(previous) {
        return Ok(if previous > 0 && shift(previous - 1) {
            Ok(previous - 1)
        } else {
            Err(101)
        });
    }
    Ok(Ok(previous))
}
/// The same actual structural boundary guards writing, deletion and erasure; no later incidental run substitutes for the field start.
pub(super) fn bounds(
    frame: &Frame,
    id: usize,
    end: usize,
    ledger: &mut Ledger,
) -> Result<Result<Span, u8>, DisplayError> {
    use crate::screen::field::DbcsType;
    let field = *frame.fields.get(id).ok_or(DisplayError::InvalidFrame)?;
    let declared_end = field
        .spec
        .start
        .checked_add(field.spec.len)
        .ok_or(DisplayError::InvalidFrame)?;
    if field.spec.len == 0
        || declared_end > frame.physical_len()
        || end <= field.spec.start
        || end > declared_end
    {
        return Err(DisplayError::InvalidFrame);
    }
    if field.spec.dbcs == DbcsType::Only
        || (field.spec.dbcs == DbcsType::Either && field.either_active)
    {
        let start = field.spec.start;

        // Ordinary Only/Either removal reserves the final metadata slot, even when host data has replaced SO/SI (F72).
        if field.spec.unicode.is_none() {
            let Some(end) = end.checked_sub(1).filter(|end| *end > start) else {
                return Ok(Err(101));
            };
            return Ok(Ok(Span { start, end }));
        }
        if frame.physical(start)?.host != 14 {
            return Ok(Err(101));
        }
        let mut at = start + 1;
        while at < declared_end {
            ledger.screen.charge(R::Work, 1)?;
            match frame.physical(at)?.host {
                15 => {
                    return Ok(Ok(Span {
                        start: start + 1,
                        end: at,
                    }));
                }
                14 => return Ok(Err(101)),
                _ => at += 1,
            }
        }
        return Ok(Err(101));
    }
    Ok(Ok(Span {
        start: field.spec.start,
        end,
    }))
}
/// Validate only the touched physical glyphs: a normal Unicode-growth suffix may contain an ordinary Null after complete pairs (F71).
fn complete_glyphs(frame: &Frame, span: Span, ledger: &mut Ledger) -> Result<bool, DisplayError> {
    complete_glyphs_on(frame, span, false, ledger)
}
/// Select active editing or actual physical erasure bounds while sharing glyph validation.
fn complete_glyphs_on(
    frame: &Frame,
    span: Span,
    physical: bool,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    use super::super::super::frame::DbcsRole;
    let mut at = span.start;
    while at < span.end {
        let glyph = if physical {
            physical_glyph_span(frame, at, ledger)?
        } else {
            glyph_span(frame, at, ledger)?
        };
        let cell = if physical {
            frame.physical(at)?
        } else {
            *frame.cells.get(at).ok_or(DisplayError::InvalidFrame)?
        };
        if glyph.start != at || glyph.end > span.end || cell.dbcs == DbcsRole::Broken {
            return Ok(false);
        }
        if matches!(cell.dbcs, DbcsRole::Lead | DbcsRole::Trail) && glyph.end - glyph.start < 2 {
            return Ok(false);
        }
        at = glyph.end;
    }
    Ok(true)
}
/// Semantic values and Unicode/DBCS roles move together; only NLS is fixed to the destination, and complete tail pairs may retain Null format.
fn remove(
    buffer: &mut Buffer,
    span: Span,
    end: usize,
    preserve: bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    use super::super::super::frame::DbcsRole;
    let source = buffer.range(span.end, end)?;
    let destination = span.start - buffer.start;
    let width = span.end - span.start;
    ledger.screen.charge(R::Work, source.len() + width * 2)?;
    for (offset, index) in source.enumerate() {
        let target = destination + offset;
        let nls = buffer.cells[target].nls;
        let mut cell = buffer.cells[index];
        cell.nls = nls;
        buffer.cells[target] = cell;
    }
    let mut at = end - width;
    while at < end {
        let index = at - buffer.start;
        let pair = preserve && at + 2 <= end && pair_cells(&buffer.cells, index);
        let length = if pair { 2 } else { 1 };
        for offset in 0..length {
            let cell = &mut buffer.cells[index + offset];
            *cell = null_cell(*cell);
            if pair {
                cell.dbcs = if offset == 0 {
                    DbcsRole::Lead
                } else {
                    DbcsRole::Trail
                };
            }
        }
        at += length;
    }
    Ok(())
}
/// Open deletion removes only an empty SO/SI or joining SI/SO pair; every other boundary is a fixed operator error.
pub(super) fn delete(
    frame: &mut Frame,
    id: usize,
    position: usize,
    end: usize,
    limits: &super::super::super::limits::DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Option<Outcome>, DisplayError> {
    use super::super::super::frame::DbcsRole;
    use crate::screen::field::DbcsType;
    let field = frame.fields[id];
    let structural_field = field.spec.dbcs == DbcsType::Only
        || (field.spec.dbcs == DbcsType::Either && field.either_active);
    let preserve = structural_field || field.spec.dbcs == DbcsType::Pure;
    if field.spec.unicode.is_some() && !structural_field {
        return Ok(None);
    }
    if field.spec.dbcs == DbcsType::None
        && !matches!(
            frame.cells[position].dbcs,
            DbcsRole::ShiftOut | DbcsRole::ShiftIn
        )
    {
        return Ok(None);
    }
    let usable = match bounds(frame, id, end, ledger)? {
        Ok(span) => span,
        Err(code) => return Ok(Some(reject(code))),
    };
    if position < usable.start || position >= usable.end {
        return Ok(Some(reject(101)));
    }
    if preserve && !complete_glyphs(frame, usable, ledger)? {
        return Ok(Some(reject(101)));
    }
    let current = frame.cells[position];
    if structural_field && matches!(current.host, 14 | 15) {
        return Ok(Some(reject(101)));
    }
    let mut span = glyph_span(frame, position, ledger)?;
    if !preserve {
        let next = frame.cells.get(position + 1);
        if current.dbcs == DbcsRole::ShiftOut {
            if current.host != 14
                || !next.is_some_and(|c| c.dbcs == DbcsRole::ShiftIn && c.host == 15)
            {
                return Ok(Some(reject(101)));
            }
            span = Span {
                start: position,
                end: position + 2,
            };
        } else if current.dbcs == DbcsRole::ShiftIn {
            if current.host != 15
                || !next.is_some_and(|c| c.dbcs == DbcsRole::ShiftOut && c.host == 14)
            {
                return Ok(Some(reject(101)));
            }
            span = Span {
                start: position,
                end: position + 2,
            };
        } else if matches!(current.dbcs, DbcsRole::Lead | DbcsRole::Trail)
            && span.end - span.start < 2
        {
            return Ok(Some(reject(101)));
        }
    }
    if span.start < usable.start || span.end > usable.end {
        return Ok(Some(reject(101)));
    }
    let mut buffer = Buffer::new(
        frame,
        field.spec.start,
        field.spec.start + field.spec.len,
        limits,
        ledger,
    )?;
    remove(&mut buffer, span, usable.end, preserve, ledger)?;
    Ok(Some(commit_buffer(
        frame, id, buffer, span.start, false, limits, ledger,
    )?))
}
/// Global EraseInput stores these finite patches, preflights every selected field, then applies all removals once.
#[derive(Debug, Clone, Copy)]
pub(super) struct Erasure {
    pub(super) span: Span,
    preserve: bool,
    closing: bool,
    retained_shift: Option<usize>,
    unicode: bool,
}
impl Erasure {
    pub(super) fn writes(self) -> usize {
        self.span.end - self.span.start + usize::from(self.closing)
    }
}
/// Source EOF has an early structural rejection before bypass; the character writer's host predicate is intentional here.
pub(super) fn blocked_eof(frame: &Frame, id: usize) -> bool {
    use crate::screen::field::DbcsType;
    let field = frame.fields[id];
    (field.spec.dbcs == DbcsType::Only
        || (field.spec.dbcs == DbcsType::Either && frame.cells[field.spec.start].host == 14))
        && matches!(frame.cells[frame.controls.cursor].host, 14 | 15)
}
/// Full-glyph guards are checked at both ends before even a current-field erase can modify a neighboring field.
pub(super) fn erasure(
    frame: &Frame,
    id: usize,
    end: usize,
    kind: Erase,
    ledger: &mut Ledger,
) -> Result<Result<Erasure, u8>, DisplayError> {
    use crate::screen::field::{ContinuedSegment, DbcsType};
    let field = frame.fields[id];
    let usable = match bounds(frame, id, end, ledger)? {
        Ok(span) => span,
        Err(code) => return Ok(Err(code)),
    };
    let preserve = matches!(field.spec.dbcs, DbcsType::Only | DbcsType::Pure)
        || (field.spec.dbcs == DbcsType::Either && field.either_active);
    let ordinary_reserved = field.spec.unicode.is_none()
        && (field.spec.dbcs == DbcsType::Only
            || (field.spec.dbcs == DbcsType::Either && field.either_active));
    let mut retained_shift = None;
    // Either typing can place SI inside a continued member. Keep that delimiter when
    // erasing its payload so the retained SO and later members keep their original modes (F14).
    if ordinary_reserved && frame.physical(field.spec.start)?.host == 14 {
        let mut at = field.spec.start + 1;
        while at <= usable.end {
            ledger.screen.charge(R::Work, 1)?;
            if frame.physical(at)?.host == 15 {
                if at != usable.end {
                    if field.spec.continued == ContinuedSegment::None
                        || field.spec.dbcs != DbcsType::Either
                    {
                        return Ok(Err(101));
                    }
                    retained_shift = Some(at);
                }
                break;
            }
            at += 1;
        }
    }
    let requested = if kind == Erase::Eof {
        frame.controls.cursor
    } else if ordinary_reserved {
        usable.start + 1
    } else {
        usable.start
    };
    if requested < usable.start || requested >= usable.end {
        return Ok(Err(101));
    }
    let start = physical_glyph_span(frame, requested, ledger)?.start;
    let last = physical_glyph_span(frame, usable.end - 1, ledger)?.end;
    let declared = Span {
        start: field.spec.start,
        end: field.spec.start + field.spec.len,
    };
    if start
        < if kind == Erase::Eof {
            usable.start
        } else {
            requested
        }
        || last > declared.end
        || (preserve && last > usable.end)
    {
        return Ok(Err(18));
    }
    if preserve
        && !complete_glyphs_on(
            frame,
            Span {
                start,
                end: usable.end.max(last),
            },
            true,
            ledger,
        )?
    {
        return Ok(Err(101));
    }
    let closing = if kind == Erase::Eof && !preserve {
        if frame.physical(requested)?.host == 15
            && frame.physical(requested)?.dbcs == super::super::super::frame::DbcsRole::ShiftIn
        {
            true
        } else if !matches!(
            frame.physical(requested)?.dbcs,
            super::super::super::frame::DbcsRole::ShiftOut
                | super::super::super::frame::DbcsRole::ShiftIn
        ) {
            let mut at = requested;
            let mut found = false;
            while at < usable.end {
                ledger.screen.charge(R::Work, 1)?;
                match (frame.physical(at)?.host, frame.physical(at)?.dbcs) {
                    (15, super::super::super::frame::DbcsRole::ShiftIn) => {
                        found = true;
                        break;
                    }
                    (14, super::super::super::frame::DbcsRole::ShiftOut) => break,
                    _ => at += 1,
                }
            }
            found
        } else {
            false
        }
    } else {
        false
    };
    Ok(Ok(Erasure {
        span: Span {
            start,
            end: usable.end.max(last),
        },
        preserve,
        closing,
        retained_shift,
        unicode: field.spec.unicode.is_some(),
    }))
}
/// The caller preflights common-ledger work and all spans before applying the finite removal plan.
pub(super) fn apply_erasure(cells: &mut [super::super::super::frame::PhysicalCell], plan: Erasure) {
    for (offset, cell) in cells[plan.span.start..plan.span.end].iter_mut().enumerate() {
        erase_cell(cell, plan, plan.span.start + offset);
    }
}
/// Global field erasure writes visited physical storage directly after all plans and work have been validated.
pub(super) fn apply_physical_erasure(frame: &mut Frame, plan: Erasure) -> Result<(), DisplayError> {
    for at in plan.span.start..plan.span.end {
        erase_cell(frame.physical_mut(at)?, plan, at);
    }
    Ok(())
}
fn erase_cell(cell: &mut super::super::super::frame::PhysicalCell, plan: Erasure, at: usize) {
    use super::super::super::frame::{DbcsRole, Translated, UnicodeRole};
    if Some(at) == plan.retained_shift {
        return;
    }
    let old = *cell;
    *cell = null_cell(old);
    if plan.preserve {
        cell.dbcs = old.dbcs;
    }
    if plan.closing && at == plan.span.start {
        cell.host = 15;
        cell.translated = Translated::Scalar(' ');
        cell.dbcs = DbcsRole::ShiftIn;
        cell.unicode = plan.unicode.then_some(UnicodeRole::One);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{
            DisplayConfig, DisplayState,
            frame::{DbcsRole, NlsMarker},
            limits::DisplayLimits,
        },
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };
    use serde_json::Value;
    /// All setup goes through native host orders; no public test-only state or inferred Either flag is introduced.
    fn state(mode: u8, unicode: bool, ffw: u16, pattern: Option<&[u8]>) -> DisplayState {
        state_cp(939, mode, unicode, ffw, pattern)
    }
    /// The same actual SF construction is executed per supported codepage, including FCW82 ignored by SBCS sessions.
    fn state_cp(
        ccsid: u32,
        mode: u8,
        unicode: bool,
        ffw: u16,
        pattern: Option<&[u8]>,
    ) -> DisplayState {
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let mut body = vec![
            4,
            64,
            4,
            17,
            0,
            8,
            17,
            1,
            2,
            29,
            (ffw >> 8) as u8,
            ffw as u8,
            130,
            match mode {
                1 => 0,
                2 => 32,
                3 => 64,
                4 => 128,
                _ => panic!("test mode"),
            },
        ];
        if unicode {
            body.extend_from_slice(&[144, 4, 145, 176]);
        }
        body.extend_from_slice(&[32, 0, 8]);
        if let Some(bytes) = pattern {
            body.extend_from_slice(&[17, 1, 3, 16, 0, bytes.len() as u8]);
            body.extend_from_slice(bytes);
        }
        s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        s
    }
    /// A direct operation excludes later navigation, notification and key footer semantics.
    fn type_char(s: &mut DisplayState, ch: char) -> Result<Outcome, DisplayError> {
        super::super::character(
            &mut s.frame,
            ch,
            s.config.ccsid,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap(),
        )
    }
    /// Numeric fixture values remain independent source goals, not values reconstructed from the edited result.
    fn check_host(s: &DisplayState, row: &Value) {
        for (at, value) in row["after"]["HostPlane"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            assert_eq!(
                u64::from(s.frame.cells[at].host),
                value.as_u64().unwrap(),
                "host at {at}"
            );
        }
    }
    /// Representative Open local rewrites cover SO/SI insertion, adjacent-run merging and ordinary replacement without global reserialization.
    #[test]
    fn measured_open_overwrite_neighborhoods_match_selected_source_rows() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-dbcs.json"
        ))
        .unwrap();
        let mut checked = 0;
        let patterns: [[u8; 8]; 8] = [
            [0; 8],
            [14, 69, 65, 15, 0, 0, 0, 0],
            [0; 8],
            [0, 14, 69, 65, 15, 0, 0, 0],
            [14, 15, 0, 0, 0, 0, 0, 0],
            [14, 69, 65, 15, 14, 69, 65, 15],
            [0, 0, 0, 0, 14, 69, 65, 15],
            [14, 69, 65, 69, 65, 69, 65, 15],
        ];
        for row in data["rows"].as_array().unwrap() {
            if row["cp"] != 939
                || row["mode"] != 4
                || row["op"] != 0
                || row["route"] != 0
                || row["pos"] != 0
                || row["pattern"].as_i64().unwrap() < 0
            {
                continue;
            }
            let p = row["pattern"].as_u64().unwrap() as usize;
            if p == 2 {
                continue;
            }
            let mut s = state(4, false, 0x4000, Some(&patterns[p]));
            s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            assert_eq!(
                s.frame.fields[0].either_active,
                row["before_either_active"].as_bool().unwrap()
            );
            let ch = char::from_u32(row["scalar"].as_u64().unwrap() as u32).unwrap();
            assert!(matches!(
                type_char(&mut s, ch).unwrap(),
                Outcome::Accepted { .. }
            ));
            check_host(&s, row);
            checked += 1;
        }
        assert_eq!(checked, 14);
    }
    /// All four actual DBCS kinds retain their distinct normal wide-input behavior; only complete measured successful rows are targets.
    #[test]
    fn measured_normal_only_pure_either_and_open_wide_input() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-dbcs.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data["rows"].as_array().unwrap() {
            if row["cp"] != 939
                || row["op"] != 0
                || row["route"] != 0
                || row["pos"] != 0
                || row["scalar"] != 19968
                || !matches!(row["pattern"].as_i64(), Some(-1 | 0))
            {
                continue;
            }
            let mode = row["mode"].as_u64().unwrap() as u8;
            let pattern = [0; 8];
            let mut s = state(
                mode,
                false,
                0x4000,
                if row["pattern"] == 0 {
                    Some(&pattern)
                } else {
                    None
                },
            );
            s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            assert_eq!(
                s.frame.fields[0].either_active,
                row["before_either_active"].as_bool().unwrap()
            );
            assert!(row["result"].as_bool().unwrap());
            assert!(matches!(
                type_char(&mut s, '一').unwrap(),
                Outcome::Accepted { .. }
            ));
            check_host(&s, row);
            assert_eq!(
                s.frame.controls.cursor,
                row["after"]["cursor"].as_u64().unwrap() as usize
            );
            checked += 1;
        }
        assert_eq!(checked, 8);
    }
    /// A normal Only field may contain a short run: writing on its SI extends that local run without requiring a full-field delimiter.
    #[test]
    fn measured_only_short_run_can_extend_at_its_current_si() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-dbcs.json"
        ))
        .unwrap();
        let row = data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| {
                row["cp"] == 939
                    && row["mode"] == 1
                    && row["pattern"] == 1
                    && row["pos"] == 3
                    && row["op"] == 0
                    && row["scalar"] == 19968
                    && row["route"] == 0
            })
            .unwrap();
        let mut s = state(1, false, 0x4000, Some(&[14, 69, 65, 15, 0, 0, 0, 0]));
        s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
        assert_eq!(s.frame.controls.cursor, 5);
        assert!(matches!(
            type_char(&mut s, '一').unwrap(),
            Outcome::Accepted { .. }
        ));
        check_host(&s, row);
        assert_eq!(s.frame.cells[7].host, 15);
        assert_eq!(
            s.frame.controls.cursor,
            row["after"]["cursor"].as_u64().unwrap() as usize
        );
    }
    /// A physical FA following SI is necessary for ordinary Only completion; insert intentionally advances rather than using overwrite's hold.
    #[test]
    fn measured_only_completion_distinguishes_insert_and_following_attribute() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-only-end.json"
        ))
        .unwrap();
        let mut count = 0;
        for row in data["rows"].as_array().unwrap() {
            let mut s = state(1, false, 0x4040, None);
            if row["following"] == 1 {
                s.apply_record(
                    &build_record(2, &[4, 17, 0, 0, 17, 1, 11, 193], RecordOptions::default())
                        .unwrap(),
                )
                .unwrap();
            }
            s.frame.controls.cursor = 7;
            s.frame.controls.insert_mode = row["insert"] == 1;
            assert!(matches!(
                type_char(&mut s, '一').unwrap(),
                Outcome::Accepted { .. }
            ));
            check_host(&s, row);
            assert_eq!(
                s.frame.controls.cursor,
                row["after"]["cursor"].as_u64().unwrap() as usize
            );
            assert_eq!(
                s.frame.controls.field_exited,
                row["after"]["fieldExited"].as_bool().unwrap()
            );
            assert_eq!(
                s.frame.fields[0].exit_ready,
                row["after"]["fields"][0][3].as_bool().unwrap()
            );
            count += 1;
        }
        assert_eq!(count, 8);
    }
    /// Rejecting an Either type switch preserves its original cursor, payload, activity and MDT even when class/room checks fail later.
    #[test]
    fn either_rejection_and_resource_failure_never_commit_staged_activation() {
        for cursor in [2, 3] {
            let mut s = state(3, false, 0x4000, None);
            s.frame.controls.cursor = cursor;
            let before = s.frame.cells.clone();
            let metadata = s.frame.fields[0];
            if cursor == 2 {
                s.limits.screen.max_work = 0;
            }
            let result = type_char(&mut s, '一');
            if cursor == 2 {
                assert!(result.is_err());
            } else {
                assert_eq!(result.unwrap(), reject(97));
            }
            assert_eq!(s.frame.controls.cursor, cursor);
            assert!(s.frame.cells == before);
            assert_eq!(s.frame.fields[0].spec, metadata.spec);
            assert_eq!(s.frame.fields[0].either_active, metadata.either_active);
            assert_eq!(s.frame.fields[0].exit_ready, metadata.exit_ready);
            assert!(!s.frame.controls.master_mdt);
        }
    }
    /// Combined Either retains its newly accepted structural markers, while an on-SI combined Only edit rolls back rather than destroying the delimiter.
    #[test]
    fn combined_either_and_only_preserve_structural_boundaries() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-combined.json"
        ))
        .unwrap();
        let observed = data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| {
                row["cp"] == 939
                    && row["mode"] == 1
                    && row["pos"] == 3
                    && row["op"] == 0
                    && row["scalar"] == 19968
                    && row["route"] == 0
            })
            .unwrap();
        assert_eq!(observed["before"]["HostPlane"][5], 15);
        assert_ne!(observed["after"]["HostPlane"][5], 15);
        let mut s = state(3, true, 0x4000, None);
        s.frame.controls.cursor = 2;
        assert!(matches!(
            type_char(&mut s, '一').unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(s.frame.cells[2].host, 14);
        assert!(s.frame.fields[0].either_active);
        assert_eq!(s.frame.cells[3].host, 69);
        let mut s = state(1, true, 0x4000, None);
        s.frame.controls.cursor = 5;
        let before = s.frame.cells.clone();
        assert_eq!(type_char(&mut s, '一').unwrap(), reject(18));
        assert!(s.frame.cells == before);
    }
    /// Pure Unicode may grow into its declared physical allocation; completion is returned to T7 rather than wrapping the field here.
    #[test]
    fn pure_combined_growth_keeps_complete_pairs() {
        let mut s = state(2, true, 0x4000, None);
        s.frame.controls.cursor = 2;
        for _ in 0..4 {
            assert!(matches!(
                type_char(&mut s, '一').unwrap(),
                Outcome::Accepted { .. }
            ));
        }
        for at in [2, 4, 6, 8] {
            assert_eq!(s.frame.cells[at].host, 69);
            assert_eq!(s.frame.cells[at + 1].host, 65);
            assert!(super::super::pair(&s.frame, at));
        }
    }
    /// DBCS deletion closes complete pairs and leaves an empty structural run, not an orphan lead or an unrelated suffix rewrite.
    #[test]
    fn open_delete_merges_only_compatible_structural_role_pairs() {
        let mut s = state(4, false, 0x4000, Some(&[14, 69, 65, 15, 0, 0, 0, 0]));
        s.frame.controls.cursor = 3;
        assert!(matches!(
            super::super::delete(
                &mut s.frame,
                false,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(s.frame.cells[2].host, 14);
        assert_eq!(s.frame.cells[3].host, 15);
        let mut s = state(4, false, 0x4000, Some(&[14, 69, 65, 15, 0, 0, 0, 0]));
        s.frame.controls.cursor = 2;
        let before = s.frame.cells.clone();
        assert_eq!(
            super::super::delete(
                &mut s.frame,
                false,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap(),
            reject(101)
        );
        assert!(s.frame.cells == before);
    }
    /// Pair tails remain valid and NLS stays at its original physical positions through delete and erase.
    #[test]
    fn pure_delete_and_erase_preserve_pair_format_and_nls() {
        for erase in [false, true] {
            let mut s = state(2, false, 0x4000, None);
            s.frame.controls.cursor = 2;
            s.frame.cells[2].nls = Some(NlsMarker::Begin);
            let result = if erase {
                super::super::erase(
                    &mut s.frame,
                    Erase::Field,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap(),
                )
            } else {
                super::super::delete(
                    &mut s.frame,
                    false,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap(),
                )
            };
            assert!(matches!(result.unwrap(), Outcome::Accepted { .. }));
            assert!(s.frame.cells[2].nls == Some(NlsMarker::Begin));
            for at in [2, 4, 6, 8] {
                assert!(s.frame.cells[at].dbcs == DbcsRole::Lead);
                assert!(s.frame.cells[at + 1].dbcs == DbcsRole::Trail);
            }
        }
    }
    /// A late selected malformed field prevents every earlier EraseInput removal and preserves privacy-related field metadata.
    #[test]
    fn erase_input_plans_all_fields_before_any_dbcs_write() {
        let mut s = state(1, false, 0x4800, None);
        let mut second = s.frame.fields[0];
        second.spec.start = 20;
        second.spec.len = 8;
        second.spec.input_len = 8;
        let mut fields = s.frame.fields.to_vec();
        fields.push(second);
        s.frame.fields = fields.into_boxed_slice();
        s.frame.cells[21].dbcs = DbcsRole::Lead;
        s.frame.controls.cursor = 3;
        let before = s.frame.cells.clone();
        let result = super::super::erase(
            &mut s.frame,
            Erase::Input,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap(),
        )
        .unwrap();
        assert_eq!(result, reject(101));
        assert!(s.frame.cells == before);
        assert!(s.frame.fields.iter().all(|field| field.spec.ffw.modified()));
    }
    /// Allocation and Work refusals cannot leak secret payloads or commit cursor/MDT/type changes.
    #[test]
    fn dbcs_working_and_work_limits_preserve_secret_state() {
        for resource in 0..2 {
            let mut s = state(4, false, 0x4000, None);
            s.frame.controls.cursor = 2;
            s.frame.cells[7].translated =
                super::super::super::super::frame::Translated::Scalar('秘');
            let before = s.frame.cells.clone();
            if resource == 0 {
                // The field buffer fits alone; simultaneous scalar conversion must still account for that live allocation.
                s.limits.max_working_bytes =
                    8 * size_of::<super::super::super::super::frame::PhysicalCell>();
            } else {
                s.limits.screen.max_work = 0;
            }
            let ch = if resource == 0 { 'A' } else { '一' };
            let error = type_char(&mut s, ch).unwrap_err();
            assert!(!format!("{error:?}").contains('秘'));
            assert!(s.frame.cells == before);
            assert_eq!(s.frame.controls.cursor, 2);
            assert!(!s.frame.controls.master_mdt);
        }
    }
    /// Dup/field-mark payloads are ordinary whole-pair values here; no Dup key or field-completion operation is fabricated.
    #[test]
    fn deletion_preserves_duplicate_pair_and_rejects_partial_pure_tail() {
        let mut s = state(2, false, 0x4000, None);
        for cell in &mut s.frame.cells[4..6] {
            cell.translated = super::super::super::super::frame::Translated::Scalar('✜');
        }
        s.frame.controls.cursor = 2;
        assert!(matches!(
            super::super::delete(
                &mut s.frame,
                false,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap(),
            Outcome::Accepted { .. }
        ));
        assert!(super::super::pair(&s.frame, 2));
        assert!(
            s.frame.cells[2].translated
                == super::super::super::super::frame::Translated::Scalar('✜')
        );
        s.frame.cells[9].dbcs = DbcsRole::Broken;
        let before = s.frame.cells.clone();
        assert_eq!(
            super::super::erase(
                &mut s.frame,
                Erase::Field,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap(),
            reject(101)
        );
        assert!(s.frame.cells == before);
    }
    /// F71: accepted Pure Unicode growth can still be recovered with Delete/erase; its empty padding is not a malformed glyph.
    #[test]
    fn pure_unicode_accepted_wide_can_be_deleted_or_erased() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-after-wide.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data["rows"].as_array().unwrap() {
            if row["cp"] != 939
                || row["mode"] != 2
                || row["pos"] != 0
                || row["route"] != 0
                || !matches!(row["op"].as_u64(), Some(2 | 4 | 5))
            {
                continue;
            }
            let mut s = state(2, true, 0x4000, None);
            s.frame.controls.cursor = 2;
            assert!(matches!(
                type_char(&mut s, '一').unwrap(),
                Outcome::Accepted { .. }
            ));
            s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            let result = if row["op"] == 2 {
                super::super::delete(
                    &mut s.frame,
                    false,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap(),
                )
            } else {
                super::super::erase(
                    &mut s.frame,
                    if row["op"] == 4 {
                        Erase::Eof
                    } else {
                        Erase::Field
                    },
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap(),
                )
            }
            .unwrap();
            assert!(
                matches!(result, Outcome::Accepted { .. }),
                "operation {}: {result:?}",
                row["op"]
            );
            check_host(&s, row);
            checked += 1;
        }
        assert_eq!(checked, 3);
    }
    /// A host-received all-Null Only field has no SO/SI payload to destroy and remains recoverable by all three removal operations.
    #[test]
    fn measured_normal_only_without_sosi_accepts_null_delete_and_erases() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-dbcs.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data["rows"].as_array().unwrap() {
            if row["cp"] != 939
                || row["mode"] != 1
                || row["pattern"] != 0
                || row["pos"] != 0
                || row["route"] != 0
                || !matches!(row["op"].as_u64(), Some(2 | 4 | 5))
            {
                continue;
            }
            // Removal fixture rows repeat once per unused scalar; keep both independent observations.
            let mut s = state(1, false, 0x4000, Some(&[0; 8]));
            s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            let result = if row["op"] == 2 {
                super::super::delete(
                    &mut s.frame,
                    false,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap(),
                )
            } else {
                super::super::erase(
                    &mut s.frame,
                    if row["op"] == 4 {
                        Erase::Eof
                    } else {
                        Erase::Field
                    },
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap(),
                )
            }
            .unwrap();
            assert!(matches!(result, Outcome::Accepted { .. }));
            check_host(&s, row);
            assert!(s.frame.controls.master_mdt);
            assert!(s.frame.fields[0].spec.ffw.modified());
            checked += 1;
        }
        assert_eq!(checked, 6);
    }
    /// F72: non-Null host replacement of Only shifts preserves its reserved last slot and Field's first slot, without inventing a format error.
    #[test]
    fn measured_only_without_shifts_removes_real_ordinary_values() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-only-no-shift.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data["rows"].as_array().unwrap() {
            let cp = row["cp"].as_u64().unwrap() as u32;
            let mut s = DisplayState::new(
                DisplayConfig {
                    ccsid: cp,
                    alternate: ScreenSize::Size24x80,
                },
                DisplayLimits::default(),
            )
            .unwrap();
            let body = [
                4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 130, 0, 32, 0, 8, 17, 1, 3, 16, 0, 8, 193,
                194, 195, 196, 197, 198, 199, 200,
            ];
            s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
                .unwrap();
            s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            let result = if row["op"] == 2 {
                super::super::delete(
                    &mut s.frame,
                    false,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap(),
                )
            } else {
                super::super::erase(
                    &mut s.frame,
                    if row["op"] == 4 {
                        Erase::Eof
                    } else {
                        Erase::Field
                    },
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap(),
                )
            }
            .unwrap();
            assert!(matches!(result, Outcome::Accepted { .. }));
            check_host(&s, row);
            assert!(s.frame.controls.master_mdt);
            assert!(s.frame.fields[0].spec.ffw.modified());
            assert_eq!(s.frame.cells[9].host, 200);
            checked += 1;
        }
        assert_eq!(checked, 12);
    }
    /// R1: a received supplementary wire Four is one replaceable glyph, even in a Pure Unicode field.
    #[test]
    fn pure_unicode_overwrite_closes_received_four_before_preserving_suffix() {
        use super::super::super::super::frame::Translated;
        let mut s = state(2, true, 0x4000, None);
        let body = [
            4, 17, 0, 0, 17, 1, 3, 21, 0, 12, 217, 84, 64, 0, 4, 176, 216, 64, 220, 11, 21, 0, 10,
            217, 84, 64, 0, 4, 176, 0, 66,
        ];
        s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        assert!(super::super::four(&s.frame, 2));
        s.frame.controls.cursor = 2;
        assert!(matches!(
            type_char(&mut s, '一').unwrap(),
            Outcome::Accepted { .. }
        ));
        assert!(super::super::pair(&s.frame, 2));
        assert!(s.frame.cells[2].translated == Translated::Scalar('一'));
        assert!(s.frame.cells[4].translated == Translated::WireUnit(66));
        assert!(
            !s.frame.cells[2..10]
                .iter()
                .any(|cell| matches!(cell.translated, Translated::WireUnit(0xd800..=0xdfff)))
        );
    }
    /// R1: the moved semantic pair carries its roles with it; only NLS is fixed at the destination physical position.
    #[test]
    fn ordinary_only_delete_moves_roles_with_the_shifted_whole_pair() {
        let mut s = state(1, false, 0x4000, Some(&[193, 14, 69, 65, 15, 0, 0, 0]));
        s.frame.controls.cursor = 2;
        s.frame.cells[3].nls = Some(NlsMarker::Begin);
        assert!(super::super::pair(&s.frame, 4));
        assert!(matches!(
            super::super::delete(
                &mut s.frame,
                false,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(s.frame.cells[2].host, 14);
        assert_eq!(s.frame.cells[3].host, 69);
        assert_eq!(s.frame.cells[4].host, 65);
        assert!(super::super::pair(&s.frame, 3));
        assert!(s.frame.cells[3].nls == Some(NlsMarker::Begin));
        assert!(s.frame.cells[2].dbcs == DbcsRole::ShiftOut);
        assert!(s.frame.cells[5].dbcs == DbcsRole::ShiftIn);
    }
    /// Received Four replacement inside combined Only/Either closes both units while keeping their actual SI fixed.
    #[test]
    fn combined_overwrite_closes_four_and_fills_complete_interior_null_pair() {
        use super::super::super::super::frame::Translated;
        for mode in [1, 3] {
            let mut s = state(mode, true, 0x4000, None);
            let mut body = vec![
                4,
                64,
                4,
                17,
                0,
                8,
                17,
                1,
                2,
                29,
                64,
                0,
                130,
                if mode == 1 { 0 } else { 64 },
                144,
                4,
                145,
                176,
                32,
                0,
                12,
            ];
            if mode == 3 {
                body.extend_from_slice(&[17, 1, 3, 16, 0, 6, 14, 0, 0, 0, 0, 15]);
            }
            body.extend_from_slice(&[
                17, 1, 4, 21, 0, 12, 217, 84, 64, 0, 4, 176, 216, 64, 220, 11,
            ]);
            s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
                .unwrap();
            assert!(super::super::four(&s.frame, 3));
            assert_eq!(s.frame.cells[2].host, 14);
            assert_eq!(s.frame.cells[7].host, 15);
            s.frame.controls.cursor = 3;
            assert!(matches!(
                type_char(&mut s, '一').unwrap(),
                Outcome::Accepted { .. }
            ));
            assert_eq!(s.frame.cells[2].host, 14);
            assert_eq!(s.frame.cells[7].host, 15);
            assert!(super::super::pair(&s.frame, 3));
            assert!(super::super::pair(&s.frame, 5));
            assert!(s.frame.cells[5..7].iter().all(|cell| cell.host == 0));
            assert!(
                !s.frame.cells[3..7]
                    .iter()
                    .any(|cell| matches!(cell.translated, Translated::WireUnit(0xd800..=0xdfff)))
            );
        }
    }
    /// F73: received inline SOSI works without FCW82; field-mode None still refuses genuinely wide ordinary input with 97.
    #[test]
    fn measured_default_mode_inline_run_supports_narrow_input_and_eof_closure() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-default-inline.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data["rows"].as_array().unwrap() {
            if row["pos"] != 1 {
                continue;
            }
            let cp = row["cp"].as_u64().unwrap() as u32;
            let mut s = DisplayState::new(
                DisplayConfig {
                    ccsid: cp,
                    alternate: ScreenSize::Size24x80,
                },
                DisplayLimits::default(),
            )
            .unwrap();
            let body = [
                4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 32, 0, 8, 17, 1, 3, 16, 0, 8, 14, 69, 65,
                15, 0, 0, 0, 0,
            ];
            s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
                .unwrap();
            assert!(s.frame.fields[0].spec.dbcs == crate::screen::field::DbcsType::None);
            s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            let original = s.frame.cells.clone();
            assert_eq!(type_char(&mut s, '一').unwrap(), reject(97));
            assert!(s.frame.cells == original);
            let result = if row["op"] == 0 {
                type_char(&mut s, 'A')
            } else {
                super::super::erase(
                    &mut s.frame,
                    Erase::Eof,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap(),
                )
            }
            .unwrap();
            assert!(matches!(result, Outcome::Accepted { .. }));
            check_host(&s, row);
            assert_eq!(
                s.frame.controls.cursor,
                row["after"]["cursor"].as_u64().unwrap() as usize
            );
            checked += 1;
        }
        assert_eq!(checked, 8);
    }
    /// A literal Unicode fallback byte is not an inline structural control without its actual received shift role.
    #[test]
    fn literal_unicode_fallback_shift_bytes_do_not_select_inline_mode() {
        use super::super::super::super::frame::{Translated, UnicodeRole};
        let mut s = state(4, true, 0x4000, None);
        s.frame.fields[0].spec.dbcs = crate::screen::field::DbcsType::None;
        for at in [2, 3] {
            s.frame.cells[at].host = if at == 2 { 14 } else { 15 };
            s.frame.cells[at].dbcs = DbcsRole::None;
            s.frame.cells[at].unicode = Some(UnicodeRole::One);
            s.frame.cells[at].translated = Translated::WireUnit(if at == 2 { 14 } else { 15 });
        }
        assert!(!has_inline(&s.frame, 0, 10, &mut Ledger::new(s.limits, 0).unwrap()).unwrap());
    }
    /// F74: each actual codepage constructor parses SF itself; ignored mode flags and genuine encoding rejection remain distinct.
    #[test]
    fn five_codepage_entry_matches_source_without_accepting_plain_substitution() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-five-codepages.json"
        ))
        .unwrap();
        let mut checked = 0;
        let mut source = 0;
        let mut preserved = 0;
        for row in data["rows"].as_array().unwrap() {
            let cp = row["ccsid"].as_u64().unwrap() as u32;
            let mode = row["mode"].as_u64().unwrap() as u8;
            let mut s = state_cp(cp, mode, false, 0x4000, None);
            s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            if matches!(cp, 37 | 273) {
                assert!(s.frame.fields[0].spec.dbcs == crate::screen::field::DbcsType::None);
            }
            let kind = s.frame.fields[0].spec.dbcs;
            for (name, expected) in [
                ("only_field", crate::screen::field::DbcsType::Only),
                ("pure_field", crate::screen::field::DbcsType::Pure),
                ("either_field", crate::screen::field::DbcsType::Either),
                ("open_field", crate::screen::field::DbcsType::Open),
            ] {
                assert_eq!(kind == expected, row[name].as_bool().unwrap());
            }
            let before = s.frame.cells.clone();
            let prior = s.frame.fields[0];
            let cursor = s.frame.controls.cursor;
            let ch = char::from_u32(row["scalar"].as_u64().unwrap() as u32).unwrap();
            let outcome = type_char(&mut s, ch).unwrap();
            if matches!(cp, 37 | 273) && ch == '一' {
                assert_eq!(outcome, Outcome::Encoding);
                assert!(s.frame.cells == before);
                assert_eq!(s.frame.controls.cursor, cursor);
                assert_eq!(s.frame.fields[0].spec, prior.spec);
                assert_eq!(s.frame.fields[0].either_active, prior.either_active);
                preserved += 1;
            } else if matches!(mode, 1 | 2) && ch == 'A' && !matches!(cp, 37 | 273) {
                assert_eq!(outcome, reject(96));
                assert!(s.frame.cells == before);
                source += 1;
            } else {
                assert!(matches!(outcome, Outcome::Accepted { .. }));
                check_host(&s, row);
                assert_eq!(
                    s.frame.controls.master_mdt,
                    row["after"]["masterMDT"].as_bool().unwrap()
                );
                source += 1;
            }
            if !(matches!(cp, 37 | 273) && ch == '一') {
                assert_eq!(
                    u64::from(s.frame.fields[0].spec.ffw.raw()),
                    row["after"]["fields"][0][2].as_u64().unwrap()
                );
                assert_eq!(
                    s.frame.controls.master_mdt,
                    row["after"]["masterMDT"].as_bool().unwrap()
                );
            }
            checked += 1;
        }
        assert_eq!((checked, source, preserved), (80, 64, 16));
    }
    /// A valid short combined Either field lacks room for SO + a complete glyph + SI; this is an input fit refusal, not frame corruption.
    #[test]
    fn short_combined_either_rejects_before_staged_activation() {
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        s.apply_record(
            &build_record(
                2,
                &[
                    4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 130, 64, 144, 4, 145, 176, 32, 0, 4,
                ],
                RecordOptions::default(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(s.frame.fields[0].spec.len, 4);
        assert!(s.frame.fields[0].spec.unicode.is_some());
        s.frame.controls.cursor = 2;
        let before = s.frame.cells.clone();
        let before_fields = s.frame.fields.clone();
        let result = type_char(&mut s, '一');
        assert!(
            matches!(
                result,
                Ok(Outcome::Operator {
                    code: 18,
                    cursor: None
                })
            ),
            "{result:?}"
        );
        assert!(s.frame.cells == before);
        assert_eq!(s.frame.fields.len(), before_fields.len());
        assert!(
            s.frame
                .fields
                .iter()
                .zip(before_fields.iter())
                .all(|(field, old)| field.spec == old.spec
                    && field.either_active == old.either_active
                    && field.exit_ready == old.exit_ready)
        );
        assert_eq!(s.frame.controls.cursor, 2);
        assert!(!s.frame.controls.master_mdt);
    }
    /// Mutation of the interior left shift must be observable beyond the replaced Four; the following wide glyph keeps its value and NLS stays physical.
    #[test]
    fn combined_four_replacement_preserves_following_wide_glyph() {
        use super::super::super::super::frame::Translated;
        for mode in [1, 3] {
            let mut s = state(mode, true, 0x4000, None);
            let mut body = vec![
                4,
                64,
                4,
                17,
                0,
                8,
                17,
                1,
                2,
                29,
                64,
                0,
                130,
                if mode == 1 { 0 } else { 64 },
                144,
                4,
                145,
                176,
                32,
                0,
                16,
            ];
            if mode == 3 {
                body.extend_from_slice(&[17, 1, 3, 16, 0, 8, 14, 0, 0, 0, 0, 0, 0, 15]);
            }
            body.extend_from_slice(&[
                17, 1, 4, 21, 0, 14, 217, 84, 64, 0, 4, 176, 216, 64, 220, 11, 78, 140,
            ]);
            s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
                .unwrap();
            assert!(super::super::four(&s.frame, 3));
            assert!(s.frame.cells[7].translated == Translated::WireUnit(0x4e8c));
            assert_eq!(s.frame.cells[9].host, 15);
            s.frame.cells[5].nls = Some(NlsMarker::Begin);
            s.frame.cells[7].nls = Some(NlsMarker::End);
            s.frame.controls.cursor = 3;
            assert!(matches!(
                type_char(&mut s, '一').unwrap(),
                Outcome::Accepted { .. }
            ));
            assert!(super::super::pair(&s.frame, 3));
            assert!(super::super::pair(&s.frame, 5));
            assert!(s.frame.cells[5].translated == Translated::WireUnit(0x4e8c));
            assert!(s.frame.cells[6].translated == Translated::WireUnit(0x4e8c));
            assert!(super::super::pair(&s.frame, 7));
            assert!(s.frame.cells[7..9].iter().all(|cell| cell.host == 0));
            assert_eq!(s.frame.cells[9].host, 15);
            assert!(s.frame.cells[5].nls == Some(NlsMarker::Begin));
            assert!(s.frame.cells[7].nls == Some(NlsMarker::End));
            assert!(
                !s.frame.cells[3..9]
                    .iter()
                    .any(|cell| matches!(cell.translated, Translated::WireUnit(0xd800..=0xdfff)))
            );
        }
    }
    /// Source F63 insertion goals distinguish reservation width from written width and forbid using a closing SI as vacant tail space.
    #[test]
    fn measured_dbcs_insert_layouts_and_occupied_shift_tail() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-dbcs.json"
        ))
        .unwrap();
        let cases = [
            (4, 0, 0, 19968),
            (4, 0, 0, 65),
            (4, 1, 0, 19968),
            (4, 1, 0, 65),
            (4, 1, 1, 19968),
            (4, 1, 1, 65),
            (4, 1, 3, 19968),
            (4, 1, 3, 65),
            (2, -1, 0, 19968),
            (1, -1, 0, 19968),
            (3, -1, 0, 19968),
            (3, 1, 1, 65),
        ];
        let mut checked = 0;
        let mut refused = 0;
        for row in data["rows"].as_array().unwrap() {
            if row["op"] != 1 {
                continue;
            }
            let key = (
                row["mode"].as_i64().unwrap(),
                row["pattern"].as_i64().unwrap(),
                row["pos"].as_i64().unwrap(),
                row["scalar"].as_i64().unwrap(),
            );
            let busy = key == (4, 6, 0, 65);
            if !busy && !cases.contains(&key) {
                continue;
            }
            let pattern = match key.1 {
                -1 => None,
                0 => Some([0; 8]),
                1 => Some([14, 69, 65, 15, 0, 0, 0, 0]),
                6 => Some([0, 0, 0, 0, 14, 69, 65, 15]),
                _ => panic!("selected source pattern"),
            };
            let mut s = state_cp(
                row["cp"].as_u64().unwrap() as u32,
                key.0 as u8,
                false,
                0x4000,
                pattern.as_ref().map(|p| p.as_slice()),
            );
            s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            s.frame.controls.insert_mode = true;
            assert_eq!(
                s.frame.fields[0].either_active,
                row["before_either_active"].as_bool().unwrap()
            );
            let before = s.frame.cells.clone();
            let result = type_char(&mut s, char::from_u32(key.3 as u32).unwrap()).unwrap();
            if busy {
                assert_eq!(result, reject(18));
                assert!(s.frame.cells == before);
                assert!(!s.frame.controls.master_mdt);
                refused += 1;
            } else {
                assert!(
                    matches!(result, Outcome::Accepted { .. }),
                    "{key:?}: {result:?}"
                );
                check_host(&s, row);
                assert_eq!(
                    s.frame.controls.cursor,
                    row["after"]["cursor"].as_u64().unwrap() as usize,
                    "{key:?}"
                );
                assert_eq!(
                    s.frame.fields[0].either_active,
                    row["either_active"].as_bool().unwrap()
                );
                assert!(s.frame.controls.master_mdt);
                checked += 1;
            }
        }
        assert_eq!(checked, 48);
        assert_eq!(refused, 4);
    }
    /// F75 uses explicit PS glyph setup; D7 preserves the next semantic glyph when Unicode width grows, independent of host setup policy.
    #[test]
    fn pure_unicode_width_growth_preserves_next_ps_glyph() {
        use super::super::super::super::frame::{Translated, UnicodeRole};
        let data: Value = serde_json::from_str(include_str!(
            "../../../../tests/data/display-edit-pure-width-loss.json"
        ))
        .unwrap();
        for row in data["rows"].as_array().unwrap() {
            assert_eq!(row["before"]["TextPlane"][3], 66);
            assert_ne!(row["after"]["TextPlane"][3], 66);
            let mut s = state_cp(row["cp"].as_u64().unwrap() as u32, 2, true, 0x4000, None);
            // Match Source putSBChar setup; this intentionally does not claim WDSF initialization of a Pure field.
            for (at, ch, host) in [(2, 'A', 193), (3, 'B', 194)] {
                let cell = &mut s.frame.cells[at];
                cell.host = host;
                cell.translated = Translated::Scalar(ch);
                cell.dbcs = DbcsRole::None;
                cell.unicode = Some(UnicodeRole::One);
            }
            s.frame.controls.cursor = 2;
            assert!(matches!(
                type_char(&mut s, '一').unwrap(),
                Outcome::Accepted { .. }
            ));
            assert!(super::super::pair(&s.frame, 2));
            assert!(s.frame.cells[4].translated == Translated::Scalar('B'));
        }
    }
}
