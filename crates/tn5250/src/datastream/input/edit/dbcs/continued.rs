//! Continued Open editing uses the same local character patches as an ordinary Open field.
//! Only insertion and deletion reflow the byte suffix, using each real segment's bounded slots.

use super::{
    Buffer, Outcome, Patch, Position, apply_patch, character_gate, classify_position, glyph_span,
    insertion, null_cell, overwrite, patch_end, prefix, reject, structural,
};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource as D},
        field::host_byte_capacity,
        frame::{DbcsRole, Frame, PhysicalCell},
        input::{
            character::{self, Prepared},
            edit::continued::{Chain, Segment},
        },
        limits::Ledger,
        write,
    },
    screen::{error::ScreenResource as R, field::Shift, model::Columns},
};
use std::ops::Range;

/// Use flat coordinates only inside a segment; the transition lands on its declared successor.
fn advance(chain: &Chain, index: usize, next: usize) -> (usize, bool) {
    let segment = &chain.segments[index];
    let limit = segment.logical().end;
    if next < limit {
        (segment.physical.start + next - segment.base, false)
    } else if let Some(successor) = chain.segments.get(index + 1) {
        (successor.physical.start, false)
    } else {
        (segment.physical.end - 1, true)
    }
}

/// Preserve physical position format when emitted data comes from another segment.
fn place(buffer: &mut Buffer, index: usize, mut value: PhysicalCell) {
    value.nls = buffer.cells[index].nls;
    buffer.cells[index] = value;
}

/// A zero with DBCSPlane role 8 occupies a physical slot but has no logical byte (F6).
fn dead(buffer: &mut Buffer, span: Range<usize>, ledger: &mut Ledger) -> Result<(), DisplayError> {
    buffer.clear(span.start, span.end, ledger)?;
    ledger.screen.charge(R::Work, span.len())?;
    for cell in &mut buffer.cells[span] {
        cell.dbcs = DbcsRole::Broken;
    }
    Ok(())
}

/// Plan overwrite within one segment. ACS tries its declared successor only when the last physical end permits it (F6/F9).
fn replace(
    frame: &mut Frame,
    chain: &mut Chain,
    mut buffer: Buffer,
    mut at: usize,
    mut prepared: Prepared,
    (ch, ccsid): (char, u32),
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let code = if prepared.columns == Columns::Two {
        5
    } else {
        101
    };
    for index in chain.current..chain.segments.len() {
        let segment = &chain.segments[index];
        let end = segment.logical().end;
        let field = &frame.fields[segment.id];
        if index != chain.current {
            let value = character::classify(ch, field, ccsid, ledger)?;
            let start = segment.physical.start;
            if let Some(code) =
                character_gate(&field.spec, start, segment.physical.end, &value, ledger)?
            {
                // A successor's local refusal can retain the new caret and terminal dead slots (F12).
                chain.write_cells(frame, &buffer, ledger)?;
                write::finalize(frame, ledger)?;
                frame.controls.cursor = start;
                return Ok(Outcome::Operator {
                    code,
                    cursor: Some(start),
                });
            }
            prepared = match character::encode(value, ledger) {
                Ok(value) => value,
                Err(DisplayError::Encoding) => return Ok(Outcome::Encoding),
                Err(error) => return Err(error),
            };
        }
        let wide = prepared.columns == Columns::Two;
        let Some(role) = classify_position(&buffer, at, end, ledger)? else {
            return Ok(reject(101));
        };
        ledger.screen.charge(R::Work, 128)?;
        let plan = overwrite(wide, prefix(&buffer, at, end, ledger)?);
        if let Some(plan) = plan
            && patch_end(at, plan, prepared.columns).is_some_and(|written| written <= end)
        {
            apply_patch(&mut buffer, at, plan, prepared, false, ledger)?;
            let (cursor, complete) =
                if field.spec.ffw.shift() == Shift::SignedNumeric && at + 2 == end {
                    (segment.physical.end - 2, true)
                } else {
                    advance(chain, index, at + plan.advance)
                };
            chain.current = index;
            return chain.commit(frame, buffer, cursor, complete, ledger);
        }
        let terminal = chain.segments.last().ok_or(DisplayError::InvalidFrame)?;
        let retry = (wide || role == Position::Si)
            && end - at < 4
            && terminal.physical.end > segment.physical.end;
        let padding = at + 1..end;
        ledger.screen.charge(R::Work, padding.len())?;
        if !retry
            || (wide && role == Position::Si && end - at == 1)
            || buffer.cells[padding.clone()]
                .iter()
                .any(|cell| cell.host != 0)
        {
            return Ok(reject(code));
        }
        dead(&mut buffer, padding, ledger)?;
        at = end;
    }
    Ok(reject(code))
}

/// Choose the plain formatter for an actual Open field, leaving the ordinary DBCS editor separate.
pub(in crate::datastream::input::edit) fn character(
    frame: &mut Frame,
    id: usize,
    end: usize,
    ch: char,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let field = frame.fields[id];
    let position = frame.controls.cursor;
    let value = character::classify(ch, &field, ccsid, ledger)?;
    if let Some(code) = character_gate(&field.spec, position, end, &value, ledger)? {
        return Ok(reject(code));
    }
    let mut chain = Chain::new(frame, id, ledger)?;
    let segment = &chain.segments[chain.current];
    let signed = field.spec.ffw.shift() == Shift::SignedNumeric;
    let last_data = if signed {
        position + 2 == end
    } else {
        position + 1 == end && chain.current + 1 == chain.segments.len()
    };
    if last_data && field.spec.ffw.requires_exit() && frame.controls.field_exited {
        return Ok(reject(24));
    }
    let glyph = glyph_span(frame, position, ledger)?;
    if glyph.start < segment.physical.start || glyph.end > end {
        return Ok(reject(101));
    }
    let at = segment.base + glyph.start - segment.physical.start;
    let prepared = match character::encode(value, ledger) {
        Ok(prepared) => prepared,
        Err(DisplayError::Encoding) => return Ok(Outcome::Encoding),
        Err(error) => return Err(error),
    };
    let buffer = chain.buffer(frame, ledger)?;
    if frame.controls.insert_mode {
        insert(frame, &chain, buffer, at, prepared, ledger)
    } else {
        replace(frame, &mut chain, buffer, at, prepared, (ch, ccsid), ledger)
    }
}

#[derive(Clone, Copy)]
struct WireCell {
    cell: PhysicalCell,
    typed: bool,
}

struct TypedPatch {
    cells: Buffer,
    glyph: usize,
    consumes_shift: bool,
}

#[derive(Clone, Copy)]
struct PlacedGlyph {
    segment: usize,
    slot: usize,
}

struct Reflow {
    buffer: Buffer,
    glyph: Option<PlacedGlyph>,
}

struct Placement<'a> {
    remaining: &'a [WireCell],
    reopen: bool,
    glyph: Option<PlacedGlyph>,
}

/// Encode the small local patch once, then relocate it with the surrounding DBCS data.
fn insert(
    frame: &mut Frame,
    chain: &Chain,
    buffer: Buffer,
    at: usize,
    value: Prepared,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let segment = &chain.segments[chain.current];
    let Some(kind) = classify_position(&buffer, at, segment.logical().end, ledger)? else {
        return Ok(reject(101));
    };
    let plan = insertion(value.columns == Columns::Two, false, false, kind);
    let width = patch_end(0, plan, value.columns).ok_or(DisplayError::InvalidFrame)?;
    ledger.reserve(width * size_of::<PhysicalCell>())?;
    let mut cells = Buffer {
        start: 0,
        cells: vec![null_cell(buffer.cells[at]); width],
    };
    let glyph = apply_patch(&mut cells, 0, plan, value, false, ledger)?;
    let consumes_shift =
        matches!(plan.patches[0], Some(Patch::Shift(byte)) if byte == buffer.cells[at].host);
    let patch = TypedPatch {
        cells,
        glyph,
        consumes_shift,
    };
    let Some(result) = reflow(frame, chain, buffer, at, Some(&patch), ledger)? else {
        return Ok(reject(18));
    };
    let glyph = result.glyph.ok_or(DisplayError::InvalidFrame)?;
    let (cursor, complete) = advance(chain, glyph.segment, glyph.slot + value.columns.count());
    let ffw = frame.fields[segment.id].spec.ffw;
    // ACS writes the last cell before attempting a missing successor (F8).
    let complete = (complete && (ffw.auto_enter() || ffw.requires_exit()))
        || (ffw.shift() == Shift::SignedNumeric && at + 2 == segment.logical().end);
    chain.commit(frame, result.buffer, cursor, complete, ledger)
}

/// The ACS compaction phase owns an EBCDIC suffix, so only a touching SI/SO pair is redundant.
fn append(cells: &mut Vec<WireCell>, cell: PhysicalCell, typed: bool) {
    if cell.dbcs == DbcsRole::ShiftOut
        && cells
            .last()
            .is_some_and(|previous| previous.cell.dbcs == DbcsRole::ShiftIn)
    {
        cells.pop();
    } else {
        cells.push(WireCell { cell, typed });
    }
}

/// Open's return length can affect the size it inspects, while native edits own only the declared cells (F10).
fn editable_suffix(
    frame: &Frame,
    segment: &Segment,
    buffer: &Buffer,
    physical: usize,
    ledger: &mut Ledger,
) -> Result<Option<Range<usize>>, DisplayError> {
    let field = &frame.fields[segment.id];
    let Some(width) = host_byte_capacity(field.spec) else {
        return Ok(None);
    };
    if width > field.spec.len {
        return Ok(None);
    }
    let start = segment.base + physical.saturating_sub(segment.physical.start);
    let end = segment.base + width;
    if start >= end {
        return Ok(None);
    }
    let excluded = end..segment.logical().end;
    ledger.screen.charge(R::Work, excluded.len())?;
    if buffer.cells[excluded]
        .iter()
        .any(|cell| cell.host != 0 || cell.unicode.is_some())
    {
        return Ok(None);
    }
    Ok(Some(start..end))
}

/// Build and place a bounded suffix. The physical filter is distinct from the declared traversal order (F9).
fn reflow(
    frame: &Frame,
    chain: &Chain,
    mut buffer: Buffer,
    at: usize,
    patch: Option<&TypedPatch>,
    ledger: &mut Ledger,
) -> Result<Option<Reflow>, DisplayError> {
    let active = &chain.segments[chain.current];
    let physical = active.physical.start + at - active.base;
    let limits = ledger.limits();
    let count = limits.checked_add(
        D::WorkingBytes,
        chain.width,
        patch.map_or(0, |p| p.cells.cells.len()),
    )?;
    ledger.reserve(limits.checked_product(D::WorkingBytes, count, size_of::<WireCell>())?)?;
    ledger.reserve(limits.checked_product(
        D::WorkingBytes,
        chain.segments.len(),
        size_of::<(usize, Range<usize>)>(),
    )?)?;
    let mut cells: Vec<WireCell> = Vec::with_capacity(count);
    let mut spans = Vec::with_capacity(chain.segments.len());
    for (index, segment) in chain.segments.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        if segment.physical.end <= physical {
            // Source erase still touches the declaration suffix. Refuse if its physical filter omitted real values.
            let omitted = segment.logical();
            if index > chain.current {
                ledger.screen.charge(R::Work, omitted.len())?;
                if buffer.cells[omitted].iter().any(|cell| cell.host != 0) {
                    return Ok(None);
                }
            }
            continue;
        }
        let Some(span) = editable_suffix(frame, segment, &buffer, physical, ledger)? else {
            return Ok(None);
        };
        ledger.screen.charge(R::Work, span.len())?;
        for slot in span.clone() {
            let old = buffer.cells[slot];
            if slot == at
                && let Some(patch) = patch
            {
                for (index, &cell) in patch.cells.cells.iter().enumerate() {
                    append(&mut cells, cell, index == patch.glyph);
                }
                if patch.consumes_shift {
                    continue;
                }
            }
            if old.dbcs != DbcsRole::Broken || old.host != 0 {
                append(&mut cells, old, false);
            }
        }
        spans.push((index, span));
    }
    while cells
        .last()
        .is_some_and(|slot| slot.cell.host == 0 && !slot.typed)
    {
        ledger.screen.charge(R::Work, 1)?;
        cells.pop();
    }

    let mut placement = Placement {
        remaining: &cells,
        reopen: false,
        glyph: None,
    };
    for (index, span) in spans {
        let segment = &chain.segments[index];
        ledger.screen.charge(R::Work, span.start - segment.base)?;
        let mut shifted =
            buffer.cells[segment.base..span.start]
                .iter()
                .fold(false, |mode, cell| match cell.dbcs {
                    DbcsRole::ShiftOut => true,
                    DbcsRole::ShiftIn => false,
                    _ => mode,
                });
        buffer.clear(span.start, span.end, ledger)?;
        if placement.remaining.is_empty() {
            if shifted {
                return Ok(None);
            }
            continue;
        }
        let mut start = span.start;
        if placement.reopen {
            if span.len() < 4 {
                dead(&mut buffer, span, ledger)?;
                continue;
            }
            structural(&mut buffer, start, 14, false, ledger)?;
            start += 1;
            shifted = true;
            placement.reopen = false;
        }
        if !placement.pack(&mut buffer, start..span.end, shifted, index, ledger)? {
            return Ok(None);
        }
    }
    Ok(if placement.remaining.is_empty() && !placement.reopen {
        Some(Reflow {
            buffer,
            glyph: placement.glyph,
        })
    } else {
        None
    })
}

impl Placement<'_> {
    /// When a pair cannot occupy the remaining slots, close the run and resume in the next real segment.
    fn pack(
        &mut self,
        buffer: &mut Buffer,
        span: Range<usize>,
        mut shifted: bool,
        index: usize,
        ledger: &mut Ledger,
    ) -> Result<bool, DisplayError> {
        let mut at = span.start;
        while at < span.end
            && let Some(cell) = self.remaining.first().copied()
        {
            ledger.screen.charge(R::Work, 1)?;
            let left = span.end - at;
            match cell.cell.dbcs {
                DbcsRole::ShiftOut if left < 4 => {
                    dead(buffer, at..span.end, ledger)?;
                    return Ok(true);
                }
                DbcsRole::Lead if shifted && left < 3 => {
                    structural(buffer, at, 15, false, ledger)?;
                    dead(buffer, at + 1..span.end, ledger)?;
                    self.reopen = true;
                    return Ok(true);
                }
                DbcsRole::Lead => {
                    let Some(trail) = self
                        .remaining
                        .get(1)
                        .filter(|tail| tail.cell.dbcs == DbcsRole::Trail)
                    else {
                        return Ok(false);
                    };
                    if !shifted || left < 2 {
                        return Ok(false);
                    }
                    if cell.typed {
                        self.glyph = Some(PlacedGlyph {
                            segment: index,
                            slot: at,
                        });
                    }
                    place(buffer, at, cell.cell);
                    place(buffer, at + 1, trail.cell);
                    at += 2;
                    self.remaining = &self.remaining[2..];
                    continue;
                }
                DbcsRole::Trail => return Ok(false),
                DbcsRole::ShiftOut => shifted = true,
                DbcsRole::ShiftIn => shifted = false,
                _ if shifted => return Ok(false),
                _ => (),
            }
            if cell.typed {
                self.glyph = Some(PlacedGlyph {
                    segment: index,
                    slot: at,
                });
            }
            place(buffer, at, cell.cell);
            self.remaining = &self.remaining[1..];
            at += 1;
        }
        Ok(!shifted)
    }
}

/// Remove a complete physical glyph or structural pair, then reflow the shifted suffix.
pub(in crate::datastream::input::edit) fn delete(
    frame: &mut Frame,
    id: usize,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let chain = Chain::new(frame, id, ledger)?;
    let segment = &chain.segments[chain.current];
    let cell = frame.cells[position];
    let glyph = glyph_span(frame, position, ledger)?;
    let pair_end = match cell.dbcs {
        DbcsRole::ShiftOut => Some(DbcsRole::ShiftIn),
        DbcsRole::ShiftIn => Some(DbcsRole::ShiftOut),
        _ => None,
    };
    let (start, width) = if let Some(pair_end) = pair_end {
        if position + 1 >= segment.physical.end || frame.cells[position + 1].dbcs != pair_end {
            return Ok(reject(101));
        }
        (position, 2)
    } else if cell.dbcs == DbcsRole::Broken && cell.host == 0 {
        (position, 2)
    } else {
        (glyph.start, glyph.end - glyph.start)
    };
    if start < segment.physical.start || start + width > segment.physical.end {
        return Ok(reject(101));
    }
    let at = segment.base + start - segment.physical.start;
    let mut buffer = chain.buffer(frame, ledger)?;
    buffer.left(at, at + width, chain.width, ledger)?;
    let Some(result) = reflow(frame, &chain, buffer, at, None, ledger)? else {
        return Ok(reject(18));
    };
    chain.commit(frame, result.buffer, start, false, ledger)
}

#[cfg(test)]
mod tests {
    use crate::{
        datastream::{
            DisplayConfig, DisplayState,
            frame::DbcsRole,
            input::{
                edit::{Outcome, delete},
                navigation,
            },
            limits::{DisplayLimits, Ledger},
        },
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };

    const HEAD: usize = 329;

    fn fixture(reversed: bool, max_return: Option<u8>) -> (DisplayState, usize, usize) {
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let (middle, last) = if reversed { (9, 7) } else { (7, 9) };
        let mut body = vec![4, 0x11, 0, 8];
        for (row, role, text) in [
            (5, 1, &[0x0e, 0x44, 0x82, 0x44, 0x84, 0x0f, 0xe7, 0][..]),
            (middle, 3, &[0xe8, 0xe9][..]),
            (last, 2, if reversed { &[0xe2, 0xe3][..] } else { &[] }),
        ] {
            body.extend_from_slice(&[0x11, row, 9, 0x1d, 0x40, 0]);
            if role == 1 {
                body.extend_from_slice(&[0x82, 0x80]);
            }
            if let Some(capacity) = max_return {
                body.extend_from_slice(&[0x92, 0, 0x93, capacity]);
            }
            body.extend_from_slice(&[0x86, role, 0x20, 0, 8, 0x10, 0, text.len() as u8]);
            body.extend_from_slice(text);
        }
        state
            .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        (
            state,
            (usize::from(middle) - 1) * 80 + 9,
            (usize::from(last) - 1) * 80 + 9,
        )
    }

    fn type_key(state: &mut DisplayState, cursor: usize, ch: char, insert: bool) -> Outcome {
        state.frame.controls.cursor = cursor;
        state.frame.controls.insert_mode = insert;
        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        navigation::character(&mut state.frame, ch, 939, &state.limits, &mut ledger).unwrap()
    }

    fn bytes(state: &DisplayState, at: usize) -> Vec<u8> {
        state.frame.cells[at..at + 8]
            .iter()
            .map(|cell| cell.host)
            .collect()
    }

    #[test]
    fn open_chain_moves_a_wide_edit_and_retains_shift_roles() {
        let (mut state, middle, _) = fixture(false, None);
        assert!(matches!(
            type_key(&mut state, HEAD + 6, '一', false),
            Outcome::Accepted { .. }
        ));
        assert_eq!(state.frame.controls.cursor, middle + 3);
        assert_eq!(
            bytes(&state, HEAD),
            [14, 0x44, 0x82, 0x44, 0x84, 15, 0xe7, 0]
        );
        assert_eq!(bytes(&state, middle), [14, 0x45, 0x41, 15, 0, 0, 0, 0]);
        assert!(state.frame.cells[HEAD + 7].dbcs == DbcsRole::Broken);
        assert!(state.frame.cells[middle + 1].dbcs == DbcsRole::Lead);

        let (mut state, middle, _) = fixture(false, None);
        assert!(matches!(
            type_key(&mut state, HEAD + 6, '一', true),
            Outcome::Accepted { .. }
        ));
        assert_eq!(state.frame.controls.cursor, middle + 3);
        assert_eq!(bytes(&state, HEAD), [14, 0x44, 0x82, 0x44, 0x84, 15, 0, 0]);
        assert_eq!(
            bytes(&state, middle),
            [14, 0x45, 0x41, 15, 0xe7, 0, 0xe8, 0xe9]
        );
        assert!(
            state.frame.cells[HEAD + 6..HEAD + 8]
                .iter()
                .all(|cell| cell.dbcs == DbcsRole::Broken)
        );
    }

    #[test]
    fn open_chain_deletion_reflows_and_reverse_fit_preserves_tail_content() {
        let (mut state, middle, _) = fixture(false, None);
        state.frame.controls.cursor = HEAD + 1;
        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        assert!(matches!(
            delete(&mut state.frame, false, &state.limits, &mut ledger).unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(
            bytes(&state, HEAD),
            [14, 0x44, 0x84, 15, 0xe7, 0, 0xe8, 0xe9]
        );
        assert_eq!(bytes(&state, middle), [0; 8]);

        let (mut state, middle, last) = fixture(true, None);
        assert_eq!(
            type_key(&mut state, middle + 7, '一', false),
            Outcome::Operator {
                code: 5,
                cursor: None
            }
        );
        assert_eq!(
            type_key(&mut state, middle + 7, '一', true),
            Outcome::Operator {
                code: 18,
                cursor: None
            }
        );
        assert_eq!(
            type_key(&mut state, middle, 'Q', true),
            Outcome::Operator {
                code: 18,
                cursor: None
            }
        );
        assert_eq!(bytes(&state, middle), [0xe8, 0xe9, 0, 0, 0, 0, 0, 0]);
        assert_eq!(bytes(&state, last), [0xe2, 0xe3, 0, 0, 0, 0, 0, 0]);
        assert!(!state.frame.controls.master_mdt);
    }

    #[test]
    fn open_chain_distinguishes_null_room_from_spaces_and_never_writes_around_a_segment() {
        let (mut state, _, last) = fixture(false, None);
        assert!(matches!(
            type_key(&mut state, last + 7, 'Q', true),
            Outcome::Accepted { completion: None }
        ));
        assert_eq!(state.frame.controls.cursor, last + 7);
        assert_eq!(state.frame.cells[last + 7].host, 0xd8);

        let (mut state, _, last) = fixture(false, None);
        let mut write = vec![4, 0x11, 0, 8, 0x11, 9, 10, 0x10, 0, 8];
        write.extend_from_slice(&[0x40; 8]);
        state
            .apply_record(&build_record(2, &write, RecordOptions::default()).unwrap())
            .unwrap();
        assert_eq!(
            type_key(&mut state, HEAD, 'Q', true),
            Outcome::Operator {
                code: 18,
                cursor: None
            }
        );
        assert_eq!(bytes(&state, last), [0x40; 8]);
        assert!(!state.frame.controls.master_mdt);

        let (mut state, middle, _) = fixture(false, Some(12));
        let before = bytes(&state, HEAD);
        assert_eq!(
            type_key(&mut state, HEAD + 6, '一', true),
            Outcome::Operator {
                code: 18,
                cursor: None
            }
        );
        assert_eq!(bytes(&state, HEAD), before);
        assert_eq!(bytes(&state, middle), [0xe8, 0xe9, 0, 0, 0, 0, 0, 0]);
        assert!(!state.frame.controls.master_mdt);
    }

    #[test]
    fn open_chain_overwrite_revalidates_the_successor_flags() {
        let (mut state, middle, _) = fixture(false, None);
        let flags = [4, 0x11, 0, 8, 0x11, 7, 9, 0x1d, 0x60, 0, 0x20, 0, 8];
        state
            .apply_record(&build_record(2, &flags, RecordOptions::default()).unwrap())
            .unwrap();
        assert_eq!(
            type_key(&mut state, HEAD + 6, '一', false),
            Outcome::Operator {
                code: 5,
                cursor: Some(middle)
            }
        );
        assert_eq!(state.frame.controls.cursor, middle);
        assert_eq!(bytes(&state, middle), [0xe8, 0xe9, 0, 0, 0, 0, 0, 0]);
        assert!(state.frame.cells[HEAD + 7].dbcs == DbcsRole::Broken);
        assert!(!state.frame.controls.master_mdt);
    }
}
