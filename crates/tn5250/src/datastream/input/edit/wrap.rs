//! A word-wrap candidate is a second change within the accepted edit's transaction.
//! Row breaks may add NUL padding, while the physical transport and NLS keep their existing owners.

use super::{Buffer, commit_unmodified, field_at, null_cell};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource},
        frame::{DbcsRole, Frame, PhysicalCell, Translated},
        limits::Ledger,
    },
    screen::{
        error::ScreenResource as R,
        field::{ContinuedSegment, DbcsType},
    },
};

fn padding(cell: PhysicalCell) -> bool {
    cell.host == 0
        && cell.unicode.is_none()
        && cell.dbcs == DbcsRole::None
        && cell.translated != Translated::Scalar('\0')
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
    let field = frame.fields[id];
    let spec = field.spec;
    if !field.word_wrap
        || spec.continued != ContinuedSegment::None
        || spec.unicode.is_some()
        || (crate::terminal_type::is_dbcs_ccsid(ccsid)
            && matches!(
                spec.dbcs,
                DbcsType::Only | DbcsType::Pure | DbcsType::Either
            ))
    {
        return Ok(());
    }
    let start = spec.start;
    let width = end - start;
    let Some(caret) = frame
        .controls
        .cursor
        .checked_sub(start)
        .filter(|&at| at < width)
    else {
        return Ok(());
    };
    let original = frame
        .cells
        .get(start..end)
        .ok_or(DisplayError::InvalidFrame)?;
    ledger.screen.charge(R::Work, width)?;
    if original
        .iter()
        .any(|cell| cell.field_attribute || cell.input_mdt)
    {
        return Ok(());
    }
    let (mut cells, first_word) = compact(original, edited - start, ledger)?;
    let columns = frame.geometry.cols();
    let first_end = width.min(columns - start % columns);
    let row_ends = std::iter::successors(Some(first_end), |&at| {
        (at < width).then(|| width.min(at + columns))
    });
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
        return Ok(());
    };
    ledger.screen.charge(R::Work, width)?;
    cells.resize(width, blank);
    for (cell, physical) in cells.iter_mut().zip(original) {
        cell.nls = physical.nls;
        cell.attribute = physical.attribute;
    }
    if cells != original {
        commit_unmodified(frame, Buffer { start, cells }, &ledger.limits(), ledger)?;
    }
    frame.controls.cursor = start + caret;
    Ok(())
}
