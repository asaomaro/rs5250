//! A word-wrap candidate is a second change within the accepted edit's transaction.
//! Row breaks may add NUL padding, while the physical transport and NLS keep their existing owners.

use super::{Buffer, commit_unmodified, continued::Chain, field_at, null_cell};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource},
        frame::{DbcsRole, Frame, PhysicalCell, Translated},
        limits::Ledger,
    },
    screen::{
        error::ScreenResource as R,
        field::{ContinuedSegment, DbcsType, FieldSpec},
    },
};

fn padding(cell: PhysicalCell) -> bool {
    cell.host == 0
        && cell.dbcs == DbcsRole::None
        && (cell.translated == Translated::WireUnit(0)
            || (cell.unicode.is_none() && cell.translated == Translated::Scalar(' ')))
}

fn space(cell: PhysicalCell) -> bool {
    cell.dbcs == DbcsRole::None
        && if cell.unicode.is_none() {
            cell.host == 0x40
        } else {
            matches!(
                cell.translated,
                Translated::Scalar(' ') | Translated::WireUnit(32)
            )
        }
}

fn separator(cell: PhysicalCell) -> bool {
    padding(cell) || space(cell)
}

/// Walk only the suffix of the edited word. Dropping an empty slot adjacent to a real
/// space leaves the original space available on an eventual cooked READ (wrap-and-unicode F2).
fn compact(
    original: &[PhysicalCell],
    edited: usize,
    ledger: &mut Ledger,
) -> Result<(Vec<PhysicalCell>, usize), DisplayError> {
    ledger.screen.charge(R::Work, original.len())?;
    let start = original[..edited]
        .iter()
        .rposition(|&cell| separator(cell))
        .map_or(0, |index| index + 1);
    let width = original.len();
    let limits = ledger.limits();
    ledger.reserve(limits.checked_product(
        DisplayResource::WorkingBytes,
        width,
        size_of::<PhysicalCell>(),
    )?)?;
    let mut cells = Vec::with_capacity(width);
    cells.extend_from_slice(&original[..start]);
    let suffix = &original[start..];
    let Some(last) = suffix.iter().rposition(|&cell| !padding(cell)) else {
        return Ok((cells, start));
    };
    let mut pending = None;
    let mut adjacent_space = false;
    for &cell in suffix[..=last].iter().rev() {
        if space(cell) {
            cells.push(cell);
            adjacent_space = true;
            pending = None;
        } else if padding(cell) {
            if !adjacent_space {
                pending = Some(cell);
            }
        } else {
            cells.extend(pending.take());
            cells.push(cell);
            adjacent_space = false;
        }
    }
    cells[start..].reverse();
    Ok((cells, start))
}

fn dbcs_boundary(cell: PhysicalCell) -> bool {
    matches!(
        cell.dbcs,
        DbcsRole::Lead
            | DbcsRole::Trail
            | DbcsRole::Broken
            | DbcsRole::ShiftOut
            | DbcsRole::ShiftIn
    )
}

/// Leave a whole-width word where it is. Otherwise put enough empty slots after its
/// delimiter to start it in the next row; the last row has no following destination.
fn reflow(
    cells: &mut Vec<PhysicalCell>,
    row_ends: impl Iterator<Item = usize>,
    (first_word, caret): (usize, usize),
    width: usize,
    blank: PhysicalCell,
    ledger: &mut Ledger,
) -> Result<Option<usize>, DisplayError> {
    let mut row_start = 0;
    let mut caret = caret;
    for end in row_ends {
        let from = row_start;
        row_start = end;
        if end == width || end > cells.len() {
            break;
        }
        if end <= first_word || dbcs_boundary(cells[end - 1]) {
            continue;
        }
        ledger.screen.charge(R::Work, end - from)?;
        let Some(at) = cells[from..end].iter().rposition(|&cell| separator(cell)) else {
            continue;
        };
        let at = from + at + 1;
        let fill = end - at;
        if fill == 0 {
            continue;
        }
        if fill > width - cells.len() {
            return Ok(None);
        }
        ledger.screen.charge(R::Work, cells.len() - at + fill)?;
        let old_len = cells.len();
        cells.resize(old_len + fill, blank);
        cells.copy_within(at..old_len, end);
        cells[at..end].fill(blank);
        if at < caret {
            caret += fill;
        }
    }
    Ok((caret < width).then_some(caret))
}

/// Both geometries use one bounded candidate. Physical NLS and field attributes stay
/// with their destination positions even when data moves to another member.
fn plan(
    original: &[PhysicalCell],
    row_ends: impl Iterator<Item = usize>,
    (edited, caret): (usize, usize),
    ledger: &mut Ledger,
) -> Result<Option<(Vec<PhysicalCell>, usize)>, DisplayError> {
    let width = original.len();
    ledger.screen.charge(R::Work, width)?;
    if original
        .iter()
        .any(|cell| cell.field_attribute || cell.input_mdt)
    {
        return Ok(None);
    }
    let (mut cells, first_word) = compact(original, edited, ledger)?;
    let blank = null_cell(original[0]);
    let Some(caret) = reflow(
        &mut cells,
        row_ends,
        (first_word, caret),
        width,
        blank,
        ledger,
    )?
    else {
        return Ok(None);
    };
    ledger.screen.charge(R::Work, width)?;
    cells.resize(width, blank);
    for (cell, physical) in cells.iter_mut().zip(original) {
        cell.nls = physical.nls;
        cell.attribute = physical.attribute;
    }
    Ok(Some((cells, caret)))
}

fn standalone(
    frame: &mut Frame,
    spec: FieldSpec,
    end: usize,
    (edited, cursor): (usize, usize),
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    let start = spec.start;
    let width = end - start;
    let Some(caret) = cursor.checked_sub(start).filter(|&at| at < width) else {
        return Ok(cursor);
    };
    let columns = frame.geometry.cols();
    let first_end = width.min(columns - start % columns);
    let row_ends = std::iter::successors(Some(first_end), |&at| {
        (at < width).then(|| width.min(at + columns))
    });
    let original = frame
        .cells
        .get(start..end)
        .ok_or(DisplayError::InvalidFrame)?;
    let Some((cells, caret)) = plan(original, row_ends, (edited - start, caret), ledger)? else {
        return Ok(cursor);
    };
    if !member_fits(frame, spec, &cells, Some(caret), ledger)? {
        return Ok(cursor);
    }
    if cells != original {
        commit_unmodified(frame, Buffer { start, cells }, &ledger.limits(), ledger)?;
    }
    Ok(start + caret)
}

/// The reflow may change a Unicode member's available width, while each return budget remains local.
fn member_fits(
    frame: &Frame,
    spec: FieldSpec,
    cells: &[PhysicalCell],
    caret: Option<usize>,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    if spec.unicode.is_none() {
        return Ok(true);
    }
    let Some(capacity) = crate::datastream::field::host_byte_capacity(spec) else {
        return Ok(false);
    };
    let translated = |at| {
        cells
            .get(at - spec.start)
            .copied()
            .or_else(|| frame.physical(at).ok())
            .map(|cell| cell.translated)
    };
    let proposed = crate::datastream::field::effective_input_len_from(&spec, translated, ledger)?;
    let return_width = if capacity < spec.len {
        let constrained = FieldSpec {
            len: capacity,
            ..spec
        };
        crate::datastream::field::effective_input_len_from(&constrained, translated, ledger)?
    } else {
        proposed
    };
    let tail = &cells[return_width.min(cells.len())..];
    ledger.screen.charge(R::Work, tail.len())?;
    Ok(caret.is_none_or(|at| at < proposed) && tail.iter().copied().all(padding))
}

/// A physical gap cannot become part of a shifted run or record half of a glyph.
pub(super) fn complete_segment(
    cells: &[PhysicalCell],
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    use crate::datastream::frame::UnicodeRole as U;
    ledger.screen.charge(R::Work, cells.len())?;
    if cells
        .first()
        .is_some_and(|first| first.dbcs == DbcsRole::Trail || first.unicode == Some(U::Trail))
        || cells
            .last()
            .is_some_and(|last| last.dbcs == DbcsRole::Lead || last.unicode == Some(U::Lead))
    {
        return Ok(false);
    }
    let mut shifted = false;
    for cell in cells {
        match cell.dbcs {
            DbcsRole::ShiftOut if !shifted => shifted = true,
            DbcsRole::ShiftIn if shifted => shifted = false,
            DbcsRole::ShiftIn | DbcsRole::ShiftOut => return Ok(false),
            _ => {}
        }
    }
    Ok(!shifted)
}

fn continued(
    frame: &mut Frame,
    id: usize,
    (edited, cursor): (usize, usize),
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    let chain = match Chain::for_input(frame, id, ledger) {
        Ok(chain) => chain,
        Err(DisplayError::InvalidFrame) => return Ok(cursor),
        Err(error) => return Err(error),
    };
    ledger.screen.charge(R::Work, chain.segments.len())?;
    let mut edited_index = 0;
    let mut cursor_index = None;
    for segment in &chain.segments {
        // ACS counts slots before the physical edit, even with reversed SBA (F4).
        edited_index += edited
            .saturating_sub(segment.physical.start)
            .min(segment.physical.len());
        if segment.physical.contains(&cursor) {
            cursor_index = Some(segment.base + cursor - segment.physical.start);
        }
    }
    let Some(caret) = cursor_index else {
        return Ok(cursor);
    };
    let original = chain.buffer(frame, ledger)?;
    let ends = chain.segments.iter().map(|segment| segment.logical().end);
    let Some((cells, caret)) = plan(&original.cells, ends, (edited_index, caret), ledger)? else {
        return Ok(cursor);
    };
    let mut target = cursor;
    for segment in &chain.segments {
        let slots = segment.logical();
        if slots.contains(&caret) {
            target = segment.physical.start + caret - slots.start;
        }
        if cells[slots.clone()] == original.cells[slots.clone()] {
            continue;
        }
        let spec = frame.fields[segment.id].spec;
        let local_caret = slots.contains(&caret).then(|| caret - slots.start);
        if spec.ffw.bypass()
            || super::glyph_span_in(&cells, slots.start, ledger)?.start < slots.start
            || super::glyph_span_in(&cells, slots.end - 1, ledger)?.end > slots.end
            || !complete_segment(&cells[slots.clone()], ledger)?
            || !member_fits(frame, spec, &cells[slots], local_caret, ledger)?
        {
            return Ok(cursor);
        }
    }
    if cells != original.cells {
        chain.write_cells(frame, &Buffer { start: 0, cells }, ledger)?;
        crate::datastream::write::finalize(frame, ledger)?;
    }
    Ok(target)
}

fn apply(
    frame: &mut Frame,
    id: usize,
    end: usize,
    (edited, cursor): (usize, usize),
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    let field = frame.fields[id];
    let spec = field.spec;
    if !field.word_wrap
        || (crate::terminal_type::is_dbcs_ccsid(ccsid)
            && matches!(
                spec.dbcs,
                DbcsType::Only | DbcsType::Pure | DbcsType::Either
            ))
    {
        return Ok(cursor);
    }
    if spec.continued == ContinuedSegment::None {
        standalone(frame, spec, end, (edited, cursor), ledger)
    } else {
        continued(frame, id, (edited, cursor), ledger)
    }
}

/// The caller supplies the cursor at the accepted character or the deletion site.
pub(in crate::datastream::input) fn after_edit(
    frame: &mut Frame,
    edited: usize,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let Some((id, end)) = field_at(frame, edited, ledger)? else {
        return Ok(());
    };
    frame.controls.cursor = apply(
        frame,
        id,
        end,
        (edited, frame.controls.cursor),
        ccsid,
        ledger,
    )?;
    Ok(())
}

/// D9/54 runs the same plan from its requested field origin and leaves the keyboard cursor and SBA alone (F3).
pub(in crate::datastream) fn after_host(
    frame: &mut Frame,
    id: usize,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let field = frame.fields[id];
    if field.word_wrap {
        crate::datastream::text::translate(frame, ccsid, ledger)?;
        let start = field.spec.start;
        let end =
            start + crate::datastream::field::effective_input_len(frame, &field.spec, ledger)?;
        apply(frame, id, end, (start, start), ccsid, ledger)?;
    }
    Ok(())
}
