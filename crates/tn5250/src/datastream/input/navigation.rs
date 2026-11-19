//! ACS PS5250::moveCursorWithMandFillCheck/processTab/processBacktab/processHome facts, native-display-input F76–F78/D35.
//! Domain rejection preserves a previously accepted character; only the outer transaction rolls back a resource or projection error.
use super::super::{
    error::DisplayError,
    frame::Frame,
    limits::{DisplayLimits, Ledger},
};
use super::{
    edit::{self, Outcome},
    validation,
};
use crate::screen::reference::{next_field_with, previous_field_with};

/// Forward FFT selection borrows metadata directly and keeps dynamic containment in the existing private frame owner.
fn next_field(
    frame: &Frame,
    current: Option<usize>,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Option<usize>, DisplayError> {
    Ok(next_field_with(
        frame.fields.len(),
        |id| &frame.fields[id].spec,
        current,
        position,
        &mut ledger.screen,
    )?)
}
/// Explicit NavigationState controls reverse progress; the global flag is never re-derived from field declarations.
fn previous_field(
    frame: &Frame,
    current: Option<usize>,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Option<usize>, DisplayError> {
    Ok(previous_field_with(
        frame.fields.len(),
        |id| &frame.fields[id].spec,
        current,
        position,
        frame.navigation.cursor_progress,
        &mut ledger.screen,
    )?)
}
/// A coordinate request is validated before mutation; only crossing to a different containing field runs mandatory/modulus checks.
fn guarded_move(
    frame: &mut Frame,
    from: Option<usize>,
    target: usize,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    if target >= frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    }
    let destination = edit::field_at(frame, target, ledger)?.map(|(id, _)| id);
    if from != destination
        && let Some(id) = from
        && let Some(code) = validation::leaving(frame, id, limits, ledger)?
    {
        let start = frame.fields[id].spec.start;
        frame.controls.cursor = start;
        return Ok(Outcome::Operator {
            code,
            cursor: Some(start),
        });
    }
    frame.controls.cursor = target;
    Ok(Outcome::Accepted { completion: None })
}

/// Internal movement vocabulary has no OS keycodes or accepted placeholders; more Source-defined operations join with their real implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Key {
    Left,
    Right,
    Up,
    Down,
    Tab,
    BackTab,
    Home,
    End,
    Newline,
    FieldExit,
    FieldPlus,
    FieldMinus,
    Dup,
    FieldMark,
    MoveTo { row: usize, col: usize },
}
/// Selecting a field and locating its start are separate: Open intentionally keeps a leading SO rather than skipping it (F77).
fn input_start(frame: &Frame, id: usize, ledger: &mut Ledger) -> Result<usize, DisplayError> {
    use crate::screen::field::DbcsType;
    ledger
        .screen
        .charge(crate::screen::error::ScreenResource::Work, 1)?;
    let field = frame.fields.get(id).ok_or(DisplayError::InvalidFrame)?;
    let cell = frame
        .cells
        .get(field.spec.start)
        .ok_or(DisplayError::InvalidFrame)?;
    let start =
        field.spec.start + usize::from(field.spec.dbcs != DbcsType::Open && cell.host == 14);
    if start >= frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    }
    Ok(start)
}
/// Actual character commit precedes completion/mandatory validation; an Operator result deliberately retains the accepted candidate (D35).
pub(super) fn character(
    frame: &mut Frame,
    ch: char,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let edited = frame.controls.cursor;
    match edit::character(frame, ch, ccsid, limits, ledger)? {
        Outcome::Accepted {
            completion: Some(id),
        } => {
            if frame.fields[id].spec.ffw.auto_enter() {
                // The handoff uses the post-edit effective end; insert completion marks ready before the later AID stage (F91).
                frame.controls.cursor = frame.fields[id].spec.start
                    + super::super::field::effective_input_len(
                        frame,
                        &frame.fields[id].spec,
                        ledger,
                    )?
                    - 1;
                if frame.controls.insert_mode {
                    frame.fields[id].exit_ready = true;
                }
                return Ok(Outcome::Aid(crate::aid_keys::AidKey::Enter));
            }
            let (origin, position) = if frame.fields[id].spec.continued
                == crate::screen::field::ContinuedSegment::None
            {
                (id, frame.controls.cursor)
            } else {
                let head = super::super::continued::chain(&frame.fields, id, ledger)?.start;
                (head, frame.fields[head].spec.start)
            };
            let Some(selected) = next_field(frame, Some(origin), position, ledger)? else {
                return Ok(Outcome::Operator {
                    code: 5,
                    cursor: None,
                });
            };
            let target = input_start(frame, selected, ledger)?;
            guarded_move(frame, Some(id), target, limits, ledger)
        }
        outcome @ Outcome::Accepted { completion: None } => {
            edit::wrap::after_edit(frame, edited, ccsid, ledger)?;
            Ok(outcome)
        }
        outcome => Ok(outcome),
    }
}
/// Physical DBCS roles, not a guessed Unicode glyph width, govern caret arithmetic; the existing overlay roles have priority over field metadata.
fn wide_caret(frame: &Frame, current: Option<usize>, ccsid: u32) -> bool {
    crate::terminal_type::is_dbcs_ccsid(ccsid)
        || frame.cells[frame.controls.cursor].unicode.is_some()
        || current.is_some_and(|id| frame.fields[id].spec.unicode.is_some())
}

/// The window uses a flat interval and a separate column test. Its edge correction can leave
/// that interval on a right-edge crossover, as measured in window research F12.
fn window_target(
    frame: &Frame,
    key: Key,
    target: usize,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    let Some(window) = frame
        .windows
        .active
        .and_then(|index| frame.windows.items.get(index))
        .filter(|window| window.cursor_restricted && window.width != 0 && window.depth != 0)
    else {
        return Ok(target);
    };
    ledger
        .screen
        .charge(crate::screen::error::ScreenResource::Work, 4)?;
    let cursor = frame.controls.cursor;
    let pitch = frame.geometry.cols();
    let first = window.origin + pitch + 3;
    let last = window.last_cell(frame.geometry)? - pitch - 3;
    let columns = first % pitch..first % pitch + usize::from(window.width);
    let inside = |at| (first..=last).contains(&at) && columns.contains(&(at % pitch));
    if !inside(cursor) || inside(target) {
        return Ok(target);
    }
    let position = match key {
        Key::Up => last / pitch * pitch + cursor % pitch,
        Key::Down => first / pitch * pitch + cursor % pitch,
        Key::Left if cursor <= first => last,
        Key::Left => (cursor / pitch - 1) * pitch + last % pitch,
        Key::Right if cursor >= last => first,
        Key::Right => (cursor / pitch + 1) * pitch + first % pitch,
        _ => return Err(DisplayError::InvalidFrame),
    };
    Ok(position)
}

/// Source Left suppression changes only field_exited; normal moves retain a vertical desired column before applying the mandatory guard.
fn direction(
    frame: &mut Frame,
    key: Key,
    ccsid: u32,
    current: Option<usize>,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    use super::super::frame::DbcsRole;
    use crate::screen::error::ScreenResource as R;
    ledger.screen.charge(R::Work, 4)?;
    if key == Key::Left && current.is_some() && frame.controls.field_exited {
        frame.controls.field_exited = false;
        return Ok(Outcome::Accepted { completion: None });
    }
    let cursor = frame.controls.cursor;
    let size = frame.cells.len();
    let cols = frame.geometry.cols();
    if let Some(hidden) = frame
        .controls
        .highlight_focus
        .filter(|focus| focus.hide_cursor)
        && let Some(id) = super::super::highlight::focused_field(frame, ledger)?
    {
        let field = frame.fields[id];
        // ACS skips the hidden extent and uses the last cell index for horizontal wrapping (F13/F14).
        let target = match key {
            Key::Left => field.spec.start.checked_sub(2).unwrap_or(size - 2),
            Key::Right => {
                let past_field = field.spec.start + field.spec.len + 1;
                if past_field < size {
                    past_field
                } else {
                    past_field % (size - 1)
                }
            }
            Key::Up => (hidden.anchor + size - cols) % size,
            Key::Down => (hidden.anchor + cols) % size,
            _ => return Err(DisplayError::InvalidFrame),
        };
        frame.controls.cursor = target;
        frame.controls.vertical_hint = None;
        return Ok(Outcome::Accepted { completion: None });
    }
    let dbcs = wide_caret(frame, current, ccsid);
    let target = match key {
        Key::Left => {
            // Only wide-caret arithmetic resets the hint; narrow movement preserves the independent prior hint (native-display-input F99/D44).
            if dbcs {
                frame.controls.vertical_hint = None;
            }
            let previous = if cursor == 0 { size - 1 } else { cursor - 1 };
            let step =
                if dbcs && matches!(frame.cells[previous].dbcs, DbcsRole::Lead | DbcsRole::Trail) {
                    2
                } else {
                    1
                };
            (cursor + size - step) % size
        }
        Key::Right => {
            if dbcs {
                frame.controls.vertical_hint = None;
            }
            let step =
                if dbcs && matches!(frame.cells[cursor].dbcs, DbcsRole::Lead | DbcsRole::Trail) {
                    2
                } else {
                    1
                };
            (cursor + step) % size
        }
        Key::Up | Key::Down => {
            if !dbcs {
                // Narrow caret arithmetic does not consume or clear a retained wide-session hint.
                if key == Key::Up {
                    if cursor < cols {
                        size - cols + cursor
                    } else {
                        cursor - cols
                    }
                } else if cursor < size - cols {
                    cursor + cols
                } else {
                    cursor % cols
                }
            } else {
                let origin = frame.controls.vertical_hint.unwrap_or(cursor);
                let desired = if key == Key::Down {
                    // Saved normal geometry may retain an alternate-geometry hint; Source wraps Down by column, not by plane modulo.
                    if origin < size - cols {
                        origin + cols
                    } else {
                        origin % cols
                    }
                } else {
                    if origin < cols {
                        size - cols + origin % cols
                    } else {
                        origin - cols
                    }
                };
                if desired >= size {
                    // Source may compute an out-of-active Up target from a retained hint. The common guard rejects it atomically (D39).
                    frame.controls.vertical_hint = None;
                    desired
                } else if frame.cells[desired].dbcs == DbcsRole::Trail {
                    frame.controls.vertical_hint = Some(desired);
                    if desired == 0 {
                        return Err(DisplayError::InvalidFrame);
                    }
                    desired - 1
                } else {
                    frame.controls.vertical_hint = None;
                    desired
                }
            }
        }
        _ => return Err(DisplayError::InvalidFrame),
    };
    if let Some(id) = current {
        let field = &frame.fields[id];
        let end = field.spec.start
            + super::super::field::effective_input_len(frame, &field.spec, ledger)?
            - 1;
        if matches!(key, Key::Up | Key::Down)
            || (key == Key::Left && cursor == field.spec.start)
            || (key == Key::Right && cursor == end)
        {
            frame.fields[id].exit_ready = true;
        }
    }
    let target = window_target(frame, key, target, ledger)?;
    guarded_move(frame, current, target, limits, ledger)
}
/// Source End scans to the declared end; READ capacity does not replace that Host extent.
fn end_in_segment(
    frame: &Frame,
    id: usize,
    row_origin: usize,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    use crate::screen::{error::ScreenResource as R, field::DbcsType};
    let field = &frame.fields[id];
    let row_start = row_origin / frame.geometry.cols() * frame.geometry.cols();
    let reserved = field.spec.dbcs == DbcsType::Only
        || (field.spec.dbcs == DbcsType::Either && field.either_active);
    let start = field.spec.start + usize::from(reserved);
    let lower = row_start.max(start);
    let upper = field
        .spec
        .start
        .checked_add(field.spec.len)
        .and_then(|end| end.checked_sub(1 + usize::from(reserved)))
        .ok_or(DisplayError::InvalidFrame)?;
    if upper >= frame.cells.len() || lower >= frame.cells.len() {
        return Err(DisplayError::InvalidFrame);
    }
    if lower <= upper {
        for at in (lower..=upper).rev() {
            ledger.screen.charge(R::Work, 1)?;
            if !matches!(frame.cells[at].host, 0 | 64) {
                return Ok(if at == upper { at } else { at + 1 });
            }
        }
    }
    Ok(lower)
}

/// Only End consults the full chain. Physical arrows and FFT tab selection retain their own rules.
fn end_target(
    frame: &Frame,
    id: usize,
    row_origin: usize,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    use super::super::{continued, frame::DbcsRole};
    use crate::screen::{error::ScreenResource as R, field::ContinuedSegment};

    let field = &frame.fields[id];
    let mut target = if field.spec.continued == ContinuedSegment::None {
        end_in_segment(frame, id, row_origin, ledger)?
    } else {
        // FFT5250::getEndPositionOfContField walks backward in registration order (continued-input F2/F9).
        let chain = continued::chain(&frame.fields, id, ledger)?;
        let mut target = frame.fields[chain.start].spec.start;
        for segment in chain.rev() {
            ledger.screen.charge(R::Work, 1)?;
            let spec = &frame.fields[segment].spec;
            if spec.continued == ContinuedSegment::None {
                continue;
            }
            target = end_in_segment(frame, segment, spec.start, ledger)?;
            if target != spec.start {
                break;
            }
        }
        target
    };
    let dynamic_end = field.spec.start
        + super::super::field::effective_input_len(frame, &field.spec, ledger)?
        - 1;
    if frame.cells[target].host == 15
        && target != dynamic_end
        && target % frame.geometry.cols() != frame.geometry.cols() - 1
    {
        target += 1;
    }
    if target >= frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    }
    if frame.cells[target].dbcs == DbcsRole::Trail {
        target = target.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
    }
    Ok(target)
}
/// Newline keeps the raw next-row position for FFT comparison while only role/host probes wrap; repeated invalid formats remain bounded by Work and logical positions (F87).
fn newline(
    frame: &mut Frame,
    current: Option<usize>,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    use super::super::frame::DbcsRole;
    use crate::screen::error::ScreenResource as R;
    let origin = frame.controls.cursor;
    let size = frame.cells.len();
    let cols = frame.geometry.cols();
    let mut position = (origin / cols + 1) * cols;
    let bound = size
        .checked_add(frame.fields.len())
        .and_then(|n| n.checked_add(1))
        .ok_or(DisplayError::InvalidFrame)?;
    let mut visits = 0;
    let selected = loop {
        visits += 1;
        ledger.screen.charge(R::Work, 1)?;
        if visits > bound {
            return Err(DisplayError::InvalidFrame);
        }
        let probe = frame.cells[position % size];
        if probe.dbcs == DbcsRole::Trail || probe.host == 14 {
            position = position
                .checked_add(1)
                .ok_or(DisplayError::InvalidAddress { offset: 0 })?;
        }
        let found = if position < size {
            edit::field_at(frame, position, ledger)?
        } else {
            None
        };
        if let Some((id, end)) = found {
            let cell = frame.cells[position];
            if !frame.fields[id].spec.ffw.bypass()
                && (position != end - 1
                    || (cell.host != 15 && !matches!(cell.dbcs, DbcsRole::Lead | DbcsRole::Trail)))
            {
                break Some(id);
            }
        }
        let from = found.map(|(id, _)| id);
        let Some(id) = next_field(frame, from, position, ledger)? else {
            position = origin;
            break edit::field_at(frame, origin, ledger)?.map(|(id, _)| id);
        };
        position = input_start(frame, id, ledger)?;
    };
    let outcome = guarded_move(frame, current, position, limits, ledger)?;
    if let Some(id) = selected {
        frame.fields[id].exit_ready = true;
    }
    Ok(outcome)
}
/// Explicit exit skips leaving checks, while Dup completion uses the guard; both return a real Enter intent instead of claiming a sent AID.
fn complete_explicit(
    frame: &mut Frame,
    id: usize,
    guard: bool,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    if frame.fields[id].spec.ffw.auto_enter() {
        frame.controls.cursor = frame.fields[id].spec.start
            + super::super::field::effective_input_len(frame, &frame.fields[id].spec, ledger)?
            - 1;
        return Ok(Outcome::Aid(crate::aid_keys::AidKey::Enter));
    }
    let Some(selected) = next_field(frame, Some(id), frame.controls.cursor, ledger)? else {
        return Ok(Outcome::Operator {
            code: 5,
            cursor: None,
        });
    };
    let target = input_start(frame, selected, ledger)?;
    if guard {
        guarded_move(frame, Some(id), target, limits, ledger)
    } else {
        frame.controls.cursor = target;
        Ok(Outcome::Accepted { completion: None })
    }
}
/// Completion processing distinguishes its own validation refusal from a later navigation/AID refusal, without a persistent runtime flag.
pub(super) fn completion_key(
    frame: &mut Frame,
    key: Key,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<(Outcome, bool), DisplayError> {
    let control = matches!(key, Key::Dup | Key::FieldMark);
    let outcome = match key {
        Key::Dup | Key::FieldMark => validation::control(
            frame,
            if key == Key::Dup {
                validation::Control::Dup
            } else {
                validation::Control::FieldMark
            },
            limits,
            ledger,
        )?,
        Key::FieldExit | Key::FieldPlus | Key::FieldMinus => validation::finish(
            frame,
            match key {
                Key::FieldExit => validation::Finish::Exit,
                Key::FieldPlus => validation::Finish::Plus,
                _ => validation::Finish::Minus,
            },
            ccsid,
            limits,
            ledger,
        )?,
        _ => return Err(DisplayError::InvalidFrame),
    };
    let processed = matches!(outcome, Outcome::Accepted { .. });
    let outcome = match outcome {
        Outcome::Accepted {
            completion: Some(id),
        } => complete_explicit(frame, id, control, limits, ledger)?,
        outcome => outcome,
    };
    Ok((outcome, processed))
}
/// GUI choices share mandatory-departure checks and the window's measured arrow correction.
pub(super) fn selection_move(
    frame: &mut Frame,
    key: super::InputKey,
    target: usize,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let arrow = match key {
        super::InputKey::Left => Some(Key::Left),
        super::InputKey::Right => Some(Key::Right),
        super::InputKey::Up => Some(Key::Up),
        super::InputKey::Down => Some(Key::Down),
        _ => None,
    };
    let current = edit::field_at(frame, frame.controls.cursor, ledger)?.map(|(id, _)| id);
    let target = arrow.map_or(Ok(target), |key| window_target(frame, key, target, ledger))?;
    let limits = ledger.limits();
    let result = guarded_move(frame, current, target, &limits, ledger)?;
    if matches!(result, Outcome::Accepted { .. }) {
        frame.controls.vertical_hint = None;
    }
    Ok(result)
}

fn tab_target(
    frame: &Frame,
    cursor: usize,
    backward: bool,
    ordinary: Option<usize>,
    ledger: &mut Ledger,
) -> Result<Option<usize>, DisplayError> {
    let Some(choice) = super::gui::tab_candidate(frame, cursor, backward, ledger)? else {
        return Ok(ordinary);
    };
    let count = frame.geometry.len();
    let distance = |at| {
        let forward = (count + at - cursor) % count;
        let distance = if backward {
            (count - forward) % count
        } else {
            forward
        };
        if distance == 0 { count } else { distance }
    };
    Ok(Some(
        if let Some(target) = ordinary.filter(|&target| distance(target) <= distance(choice)) {
            target
        } else {
            choice
        },
    ))
}

/// Movement mutates only the documented cursor/runtime flags and returns a real AID intent for Home at home; T8 owns sending and noncharacter footer.
pub(super) fn key(
    frame: &mut Frame,
    key: Key,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let cursor = frame.controls.cursor;
    let current = edit::field_at(frame, cursor, ledger)?.map(|(id, _)| id);
    match key {
        Key::Left | Key::Right | Key::Up | Key::Down => {
            direction(frame, key, ccsid, current, limits, ledger)
        }
        Key::Newline => newline(frame, current, limits, ledger),
        Key::Dup | Key::FieldMark | Key::FieldExit | Key::FieldPlus | Key::FieldMinus => {
            completion_key(frame, key, ccsid, limits, ledger).map(|(outcome, _)| outcome)
        }
        Key::MoveTo { row, col } => {
            let target = frame.geometry.position(row, col)?;
            let outcome = guarded_move(frame, current, target, limits, ledger)?;
            if matches!(outcome, Outcome::Accepted { .. }) {
                // Native FullUnicode is enabled: public coordinate landing corrects one physical trail, never an entire Four.
                if frame.cells[target].dbcs == super::super::frame::DbcsRole::Trail {
                    frame.controls.cursor =
                        target.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
                }
                frame.controls.vertical_hint = None;
            }
            Ok(outcome)
        }
        Key::End => {
            let special = current.is_some_and(|id| {
                cursor == 0
                    && frame.cells[0].host == 15
                    && matches!(
                        frame.fields[id].spec.dbcs,
                        crate::screen::field::DbcsType::Only
                            | crate::screen::field::DbcsType::Either
                    )
            });
            let (id, row_origin) = if current.is_none() || special {
                let Some(selected) = next_field(frame, current, cursor, ledger)? else {
                    return Ok(Outcome::Accepted { completion: None });
                };
                (selected, input_start(frame, selected, ledger)?)
            } else {
                (current.ok_or(DisplayError::InvalidFrame)?, cursor)
            };
            frame.controls.cursor = end_target(frame, id, row_origin, ledger)?;
            Ok(Outcome::Accepted { completion: None })
        }
        Key::Home => {
            if cursor == frame.controls.home {
                return Ok(Outcome::Aid(crate::aid_keys::AidKey::RecordBackspace));
            }
            let target = frame.controls.home;
            let cell = frame.cells.get(target).ok_or(DisplayError::InvalidFrame)?;
            let target =
                target + usize::from(crate::terminal_type::is_dbcs_ccsid(ccsid) && cell.host == 14);
            let outcome = guarded_move(frame, current, target, limits, ledger)?;
            if let Some(id) = current {
                frame.fields[id].exit_ready = true;
            }
            Ok(outcome)
        }
        Key::Tab => {
            frame.controls.vertical_hint = None;
            if let Some(id) = current {
                frame.fields[id].exit_ready = true;
            }
            let ordinary = next_field(frame, current, cursor, ledger)?
                .map(|id| input_start(frame, id, ledger))
                .transpose()?;
            let Some(target) = tab_target(frame, cursor, false, ordinary, ledger)? else {
                return Ok(Outcome::Operator {
                    code: 5,
                    cursor: None,
                });
            };
            guarded_move(frame, current, target, limits, ledger)
        }
        Key::BackTab => {
            frame.controls.vertical_hint = None;
            let mut search = cursor;
            if let Some(previous) = search.checked_sub(1) {
                let cell = frame.cells[previous];
                if crate::terminal_type::is_dbcs_ccsid(ccsid) && cell.host == 14 {
                    search = previous;
                }
            }
            // The shared selector uses a pre-decrement cursor with strict <; Source FFT uses n-1 with <= and progress at n. Do not subtract twice (F89).
            let from = edit::field_at(frame, search, ledger)?.map(|(id, _)| id);
            let selected = previous_field(frame, from, search, ledger)?;
            let ordinary = selected
                .map(|id| input_start(frame, id, ledger))
                .transpose()?;
            let Some(target) = tab_target(frame, search, true, ordinary, ledger)? else {
                return Ok(Outcome::Operator {
                    code: 5,
                    cursor: None,
                });
            };
            if let Some(id) = selected.filter(|_| ordinary == Some(target)) {
                frame.fields[id].exit_ready = true;
            }
            guarded_move(frame, current, target, limits, ledger)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, DisplayState},
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };
    use serde_json::Value;

    #[test]
    fn continued_navigation_preserves_physical_keys_and_finds_the_logical_end() {
        for (alternate, row, col, clear) in [
            (ScreenSize::Size24x80, 5, 10, &[4, 0x40][..]),
            (ScreenSize::Size27x132, 7, 15, &[4, 0x20, 0][..]),
        ] {
            for (middle_row, last_row, last_data) in [
                (row + 2, Some(row + 4), &[][..]),
                (row + 4, Some(row + 2), &[0xe2, 0xe3][..]),
                (row + 2, None, &[][..]),
            ] {
                let mut state = DisplayState::new(
                    DisplayConfig {
                        ccsid: 37,
                        alternate,
                    },
                    DisplayLimits::default(),
                )
                .unwrap();
                let mut body = [clear, &[4, 0x11, 0, 8]].concat();
                let mut field = |r, segment, bytes: &[u8]| {
                    body.extend_from_slice(&[0x11, r, col - 1, 0x1d, 0x40, 0]);
                    if let Some(role) = segment {
                        body.extend_from_slice(&[0x86, role]);
                    }
                    body.extend_from_slice(&[0x20, 0, 8, 0x10, 0, bytes.len() as u8]);
                    body.extend_from_slice(bytes);
                };
                field(row, Some(1), &[0xc1, 0, 0xc3, 0xc4, 0, 0xc6, 0xc7, 0xc8]);
                field(row + 1, None, &[0xc4, 0xc5]);
                field(middle_row, Some(3), &[0xe8, 0xe9]);
                if let Some(last) = last_row {
                    field(last, Some(2), last_data);
                }
                field(row + 5, None, &[0xc6, 0xc7]);
                let record = build_record(2, &body, RecordOptions::default()).unwrap();
                state.apply_record(&record).unwrap();
                let geometry = state.frame.geometry;
                let at = |r, c| {
                    geometry
                        .position(usize::from(r - 1), usize::from(c - 1))
                        .unwrap()
                };
                let mut check = |from, action, expected| {
                    let mut ledger = Ledger::new(state.limits, 0).unwrap();
                    state.frame.controls.cursor = from;
                    let result =
                        key(&mut state.frame, action, 37, &state.limits, &mut ledger).unwrap();
                    assert!(matches!(result, Outcome::Accepted { .. }));
                    assert_eq!(
                        state.frame.controls.cursor, expected,
                        "{action:?} from {from}"
                    );
                };
                for from in [Some(row), Some(middle_row), last_row]
                    .into_iter()
                    .flatten()
                {
                    check(at(from, col), Key::End, at(row + 2, col + 2));
                }
                if last_row == Some(row + 4) {
                    check(at(middle_row, col), Key::Left, at(middle_row, col - 1));
                    check(at(row, col + 7), Key::Right, at(row, col + 8));
                    check(at(row, col + 7), Key::Tab, at(row + 1, col));
                    check(at(middle_row, col + 1), Key::Tab, at(row + 5, col));
                    check(at(middle_row, col), Key::BackTab, at(row + 1, col));
                }
            }
        }
    }

    /// Saved synthetic Host setup is reconstructed through SF/TD, without adding a mutable public test interface.
    fn state(row: &Value) -> DisplayState {
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let ffw = row["before"]["fields"][0][2].as_u64().unwrap() as u16;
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
        ];
        if row["scenario"] == 5 {
            body.extend_from_slice(&[177, 160]);
        }
        body.extend_from_slice(&[32, 0, 3, 17, 1, 3, 16, 0, 3]);
        body.extend(
            row["before"]["HostPlane"].as_array().unwrap()[2..5]
                .iter()
                .map(|v| v.as_u64().unwrap() as u8),
        );
        body.extend_from_slice(&[17, 1, 8, 29, 64, 0, 32, 0, 3]);
        s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
        s
    }
    /// Character acceptance precedes mandatory/modulus rejection; one shared ledger covers edit, selection and leaving checks.
    #[test]
    fn accepted_character_is_retained_when_automatic_leave_rejects() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-move-acceptance.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data["rows"].as_array().unwrap() {
            let scenario = row["scenario"].as_u64().unwrap();
            let mut s = state(row);
            let mut ledger = Ledger::new(s.limits, 0).unwrap();
            let result = if matches!(scenario, 0 | 1 | 5) {
                character(
                    &mut s.frame,
                    if scenario == 5 { '3' } else { 'B' },
                    37,
                    &s.limits,
                    &mut ledger,
                )
                .unwrap()
            } else {
                key(&mut s.frame, Key::Tab, 37, &s.limits, &mut ledger).unwrap()
            };
            let sent = row["sent"].as_array().unwrap();
            if let Some(packet) = sent.first() {
                assert_eq!(
                    result,
                    Outcome::Operator {
                        code: packet[11].as_u64().unwrap() as u8,
                        cursor: Some(2)
                    }
                );
            } else {
                assert!(matches!(result, Outcome::Accepted { .. }));
            }
            for (at, byte) in row["after"]["HostPlane"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
            {
                assert_eq!(u64::from(s.frame.cells[at].host), byte.as_u64().unwrap());
            }
            assert_eq!(
                s.frame.controls.cursor,
                row["after"]["cursor"].as_u64().unwrap() as usize
            );
            assert_eq!(
                s.frame.controls.master_mdt,
                row["after"]["masterMDT"].as_bool().unwrap()
            );
            assert_eq!(
                s.frame.fields[0].spec.ffw.raw(),
                row["after"]["fields"][0][2].as_u64().unwrap() as u16
            );
            assert_eq!(
                s.frame.fields[0].exit_ready,
                row["after"]["fields"][0][3].as_bool().unwrap()
            );
            checked += 1;
        }
        assert_eq!(checked, 12);
    }
    /// Repeated nested selection cannot create a fresh budget and evade already-used Work.
    #[test]
    fn field_selection_keeps_cumulative_work_and_preserves_state_on_refusal() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-move-acceptance.json"
        ))
        .unwrap();
        let s = state(&data["rows"][0]);
        let mut limits = s.limits;
        limits.screen.max_work = 3;
        let mut ledger = Ledger::new(limits, 0).unwrap();
        ledger
            .screen
            .charge(crate::screen::error::ScreenResource::Work, 1)
            .unwrap();
        assert_eq!(
            next_field(&s.frame, Some(0), 3, &mut ledger).unwrap(),
            Some(1)
        );
        assert!(next_field(&s.frame, Some(0), 3, &mut ledger).is_err());
        assert_eq!(s.frame.controls.cursor, 4);
    }
    /// Same-field movement bypasses leave validation; moving outside validates before changing the committed cursor.
    #[test]
    fn move_to_validates_geometry_and_only_checks_real_field_departure() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-move-acceptance.json"
        ))
        .unwrap();
        let mut s = state(&data["rows"][4]);
        let mut ledger = Ledger::new(s.limits, 0).unwrap();
        assert!(matches!(
            key(
                &mut s.frame,
                Key::MoveTo { row: 0, col: 4 },
                37,
                &s.limits,
                &mut ledger
            )
            .unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(s.frame.controls.cursor, 4);
        assert!(
            key(
                &mut s.frame,
                Key::MoveTo { row: 24, col: 0 },
                37,
                &s.limits,
                &mut ledger
            )
            .is_err()
        );
        assert_eq!(s.frame.controls.cursor, 4);
        assert_eq!(
            key(
                &mut s.frame,
                Key::MoveTo { row: 0, col: 8 },
                37,
                &s.limits,
                &mut ledger
            )
            .unwrap(),
            Outcome::Operator {
                code: 20,
                cursor: Some(2)
            }
        );
    }
    /// Caret steps use the actual two-column roles inside received Four, while vertical correction retains the requested physical column.
    #[test]
    fn caret_two_column_arithmetic_and_vertical_hint_do_not_rewrite_four() {
        use super::super::super::frame::{DbcsRole, Translated};
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-move-acceptance.json"
        ))
        .unwrap();
        let mut s = state(&data["rows"][0]);
        s.frame.fields[0].spec.len = 8;
        s.frame.fields[0].spec.input_len = 8;
        s.apply_record(
            &build_record(
                2,
                &[
                    4, 17, 0, 0, 17, 1, 3, 21, 0, 12, 217, 84, 64, 0, 4, 176, 216, 64, 220, 11,
                ],
                RecordOptions::default(),
            )
            .unwrap(),
        )
        .unwrap();
        s.frame.controls.cursor = 2;
        let before = s.frame.cells.clone();
        let mut ledger = Ledger::new(s.limits, 0).unwrap();
        assert!(matches!(
            key(&mut s.frame, Key::Right, 37, &s.limits, &mut ledger).unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(s.frame.controls.cursor, 4);
        assert!(matches!(
            key(&mut s.frame, Key::Left, 37, &s.limits, &mut ledger).unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(s.frame.controls.cursor, 2);
        assert!(s.frame.cells == before);
        assert!(edit::four(&s.frame, 2));
        for (at, role) in [(81, DbcsRole::Lead), (82, DbcsRole::Trail)] {
            s.frame.cells[at].dbcs = role;
            s.frame.cells[at].translated = Translated::Scalar('漢');
        }
        assert!(matches!(
            key(&mut s.frame, Key::Down, 37, &s.limits, &mut ledger).unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(s.frame.controls.cursor, 81);
        assert_eq!(s.frame.controls.vertical_hint, Some(82));
        assert!(matches!(
            key(&mut s.frame, Key::Down, 37, &s.limits, &mut ledger).unwrap(),
            Outcome::Accepted { .. }
        ));
        // F79/F90: outside a Unicode field the narrow session ignores, and retains, the prior wide-caret hint.
        assert_eq!(s.frame.controls.cursor, 161);
        assert_eq!(s.frame.controls.vertical_hint, Some(82));
    }
    /// Suppressed Left is a real field_exited transition and does not run the cursor arithmetic or clear its vertical hint.
    #[test]
    fn left_after_field_exit_preserves_cursor_and_vertical_hint() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-move-acceptance.json"
        ))
        .unwrap();
        let mut s = state(&data["rows"][0]);
        s.frame.controls.field_exited = true;
        s.frame.controls.vertical_hint = Some(84);
        let cursor = s.frame.controls.cursor;
        assert!(matches!(
            key(
                &mut s.frame,
                Key::Left,
                37,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(s.frame.controls.cursor, cursor);
        assert_eq!(s.frame.controls.vertical_hint, Some(84));
        assert!(!s.frame.controls.field_exited);
    }
    /// F79: End follows raw declared extent beyond the row or Unicode input end and does not invoke mandatory departure validation.
    #[test]
    fn measured_end_uses_declared_host_extent_without_row_clip() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-end-navigation.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data.as_array().unwrap() {
            let unicode = row["scenario"] == 1;
            let mut s = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: ScreenSize::Size24x80,
                },
                DisplayLimits::default(),
            )
            .unwrap();
            let mut body = vec![4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 72, 7];
            if unicode {
                body.extend_from_slice(&[144, 4, 145, 176]);
            }
            body.extend_from_slice(&[32, 0, if unicode { 8 } else { 90 }]);
            if unicode {
                body.extend_from_slice(&[17, 1, 10, 200]);
            } else {
                body.extend_from_slice(&[17, 2, 6, 193]);
            }
            s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
                .unwrap();
            s.frame.controls.cursor = 3;
            let before = s.frame.cells.clone();
            assert!(matches!(
                key(
                    &mut s.frame,
                    Key::End,
                    37,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .unwrap(),
                Outcome::Accepted { .. }
            ));
            assert_eq!(
                s.frame.controls.cursor,
                row["after"]["state"]["cursor"].as_u64().unwrap() as usize
            );
            assert!(s.frame.cells == before);
            checked += 1;
        }
        assert_eq!(checked, 4);
    }
    /// F79: narrow-session landings outside a Unicode field remain on the trail; DBCS sessions retain the desired column across correction.
    #[test]
    fn measured_vertical_sequences_preserve_source_hint_conditions() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-vertical-navigation.json"
        ))
        .unwrap();
        let mut rows = 0;
        let mut steps = 0;
        for row in data.as_array().unwrap() {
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
                4, 64, 4, 17, 0, 8, 17, 2, 2, 29, 64, 0, 144, 4, 145, 176, 32, 0, 12, 19, 2, 3, 4,
                66, 0, 0,
            ];
            s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
                .unwrap();
            s.frame.controls.cursor = 82;
            assert!(matches!(
                character(
                    &mut s.frame,
                    '一',
                    cp,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .unwrap(),
                Outcome::Accepted { .. }
            ));
            assert!(s.frame.cells[82].dbcs == super::super::super::frame::DbcsRole::Lead);
            assert!(s.frame.cells[83].dbcs == super::super::super::frame::DbcsRole::Trail);
            s.frame.controls.cursor = 3;
            let mut ledger = Ledger::new(s.limits, 0).unwrap();
            for step in row["steps"].as_array().unwrap() {
                let keycode = step["key"].as_u64().unwrap();
                let movement = match keycode {
                    1005 => Key::Down,
                    1004 => Key::Up,
                    _ => panic!("unsupported numeric observation"),
                };
                assert!(matches!(
                    key(&mut s.frame, movement, cp, &s.limits, &mut ledger).unwrap(),
                    Outcome::Accepted { .. }
                ));
                assert_eq!(
                    s.frame.controls.cursor,
                    step["after"]["state"]["cursor"].as_u64().unwrap() as usize
                );
                let expected = step["after"]["hint"].as_u64().unwrap() as usize;
                assert_eq!(
                    s.frame.controls.vertical_hint,
                    if expected == 0 { None } else { Some(expected) }
                );
                steps += 1;
            }
            rows += 1;
        }
        assert_eq!((rows, steps), (8, 32));
    }
    /// Direct Field and PS-leaving observations share the same raw checksum result even when the field is unmodified.
    #[test]
    fn measured_checksum_field_and_guard_results_share_one_kernel() {
        use crate::screen::field::{Ffw, SelfCheck};
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-navigation-checksum.json"
        ))
        .unwrap();
        let setup: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-move-acceptance.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data.as_array().unwrap() {
            let mut s = state(&setup["rows"][0]);
            let host = row["host"].as_array().unwrap();
            s.frame.fields[0].spec.len = host.len();
            s.frame.fields[0].spec.input_len = host.len();
            s.frame.fields[0].spec.ffw = Ffw::new(0x4000);
            s.frame.fields[0].spec.self_check = Some(if row["modulus"] == 10 {
                SelfCheck::Mod10
            } else {
                SelfCheck::Mod11
            });
            for (at, byte) in host.iter().enumerate() {
                s.frame.cells[2 + at].host = byte.as_u64().unwrap() as u8;
            }
            s.frame.controls.cursor = 2;
            let expected = row["accepted"].as_bool().unwrap();
            let mut ledger = Ledger::new(s.limits, 0).unwrap();
            assert_eq!(
                validation::modulus(&s.frame, 0, &s.limits, &mut ledger).unwrap(),
                expected
            );
            let outcome = guarded_move(&mut s.frame, Some(0), 8, &s.limits, &mut ledger).unwrap();
            if expected {
                assert!(matches!(outcome, Outcome::Accepted { .. }));
                assert_eq!(s.frame.controls.cursor, 8);
            } else {
                assert_eq!(
                    outcome,
                    Outcome::Operator {
                        code: 21,
                        cursor: Some(2)
                    }
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 36);
    }
}

#[cfg(test)]
mod completion_tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, DisplayState},
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };
    use serde_json::Value;
    /// Source key numbers are fixture-only facts; the private path receives a closed native enum.
    fn action(value: u64) -> Key {
        match value {
            63695 => Key::FieldMinus,
            63696 => Key::FieldPlus,
            63697 => Key::FieldExit,
            63698 => Key::FieldMark,
            63699 => Key::Dup,
            _ => panic!("unknown completion key"),
        }
    }
    /// Saved command bytes, not native outputs, construct each independent synthetic input.
    fn state(row: &Value, cp: u32) -> DisplayState {
        let body: Vec<u8> = row["initial_body"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: cp,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        s
    }
    /// Compare only saved synthetic Host values; no test-only raw getter is introduced.
    fn host(s: &DisplayState, expected: &Value) {
        for (at, v) in expected.as_array().unwrap().iter().enumerate() {
            assert_eq!(
                u64::from(s.frame.cells[at].host),
                v.as_u64().unwrap(),
                "Host {at}"
            );
        }
    }
    /// Plain FFW/key combinations validate right-fill/sign/control values; T8 still owns notifications and its global footer.
    #[test]
    fn measured_plain_completion_adjust_sign_and_control_values() {
        let data: Value =
            serde_json::from_str(include_str!("../../../tests/data/display-field-exit.json"))
                .unwrap();
        let mut checked = 0;
        for row in data.as_array().unwrap() {
            let mut s = state(row, 37);
            s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            let keycode = action(row["key"].as_u64().unwrap());
            let outcome = key(
                &mut s.frame,
                keycode,
                37,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
            )
            .unwrap();
            if row["after"]["error_help_mode"] == true {
                let ffw = row["ffw"].as_u64().unwrap();
                let code = if matches!(keycode, Key::Dup | Key::FieldMark) {
                    25
                } else if ffw == 0x4600 {
                    4
                } else if matches!(ffw, 0x4008 | 0x4808) {
                    // The modified mandatory-entry row starts at field.start, so entry33 still precedes minus22.
                    33
                } else {
                    22
                };
                assert_eq!(outcome, Outcome::Operator { code, cursor: None });
            } else {
                assert!(matches!(outcome, Outcome::Accepted { .. }));
            }
            host(&s, &row["after"]["HostPlane"]);
            assert_eq!(
                s.frame.controls.cursor,
                row["after"]["cursor"].as_u64().unwrap() as usize
            );
            assert_eq!(
                s.frame.fields[0].spec.ffw.raw(),
                row["after"]["fields"][0][2].as_u64().unwrap() as u16
            );
            assert_eq!(
                s.frame.fields[0].exit_ready,
                row["after"]["fields"][0][3].as_bool().unwrap()
            );
            if row["route"] == 1 {
                assert_eq!(
                    s.frame.controls.field_exited,
                    row["after"]["fieldExited"].as_bool().unwrap()
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 120);
    }
    /// Normal DBCS rows are exact Host targets; Unicode corruption rows are separate native preservation checks.
    #[test]
    fn measured_normal_wide_completion_preserves_values_and_markers() {
        let mut checked = 0;
        for fixture in [
            include_str!("../../../tests/data/display-wide-field-exit.json"),
            include_str!("../../../tests/data/display-wide-zero-exit.json"),
            include_str!("../../../tests/data/display-wide-dup.json"),
        ] {
            let data: Value = serde_json::from_str(fixture).unwrap();
            for row in data.as_array().unwrap() {
                if row["unicode"] == true {
                    continue;
                }
                let cp = row["cp"].as_u64().unwrap() as u32;
                let mut s = state(row, cp);
                assert!(matches!(
                    edit::character(
                        &mut s.frame,
                        '一',
                        cp,
                        &s.limits,
                        &mut Ledger::new(s.limits, 0).unwrap()
                    )
                    .unwrap(),
                    Outcome::Accepted { .. }
                ));
                assert_eq!(
                    s.frame.controls.cursor,
                    row["before"]["cursor"].as_u64().unwrap() as usize
                );
                let outcome = key(
                    &mut s.frame,
                    action(row["key"].as_u64().unwrap()),
                    cp,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap(),
                )
                .unwrap();
                if row["after"]["error_help_mode"] == true {
                    assert_eq!(
                        outcome,
                        Outcome::Operator {
                            code: 25,
                            cursor: None
                        }
                    );
                } else {
                    assert!(matches!(outcome, Outcome::Accepted { .. }));
                }
                host(&s, &row["after"]["HostPlane"]);
                assert_eq!(
                    s.frame.controls.cursor,
                    row["after"]["cursor"].as_u64().unwrap() as usize
                );
                assert_eq!(
                    s.frame.fields[0].exit_ready,
                    row["after"]["fields"][0][3].as_bool().unwrap()
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 160);
    }
    /// D37/D38: the native odd prefix is a One space plus a complete U3000 pair, retaining the full typed glyph.
    #[test]
    fn unicode_pure_right_fill_keeps_glyph_and_odd_prefix() {
        use super::super::super::frame::{DbcsRole, Translated};
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-wide-field-exit.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data.as_array().unwrap() {
            if row["unicode"] != true
                || row["mode"] != 1
                || row["adjust"] != true
                || row["key"] != 63697
            {
                continue;
            }
            let cp = row["cp"].as_u64().unwrap() as u32;
            let mut s = state(row, cp);
            assert!(matches!(
                edit::character(
                    &mut s.frame,
                    '一',
                    cp,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .unwrap(),
                Outcome::Accepted { .. }
            ));
            assert!(matches!(
                key(
                    &mut s.frame,
                    Key::FieldExit,
                    cp,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .unwrap(),
                Outcome::Accepted { .. }
            ));
            assert!(s.frame.cells[5].translated == Translated::Scalar('一'));
            assert!(edit::pair(&s.frame, 5));
            assert!(s.frame.cells[2].translated == Translated::Scalar(' '));
            assert!(s.frame.cells[2].dbcs == DbcsRole::None);
            assert!(s.frame.cells[3].translated == Translated::Scalar('\u{3000}'));
            assert!(edit::pair(&s.frame, 3));
            checked += 1;
        }
        assert_eq!(checked, 4);
    }
    /// Newline preserves same-field exemption, selected ready flags on rejection, raw end wrap and no-field fallback.
    #[test]
    fn measured_newline_cursor_and_selected_flags() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-newline-navigation.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data.as_array().unwrap() {
            let cp = row["cp"].as_u64().unwrap() as u32;
            let mut s = state(row, cp);
            if row["scenario"] == 5 {
                s.frame.controls.cursor = 79;
                assert!(matches!(
                    edit::character(
                        &mut s.frame,
                        '一',
                        cp,
                        &s.limits,
                        &mut Ledger::new(s.limits, 0).unwrap()
                    )
                    .unwrap(),
                    Outcome::Accepted { .. }
                ));
            }
            s.frame.controls.cursor = row["origin"].as_u64().unwrap() as usize;
            let outcome = key(
                &mut s.frame,
                Key::Newline,
                cp,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
            )
            .unwrap();
            let after = row["after"].get("state").unwrap_or(&row["after"]);
            if after["error_help_mode"] == true {
                assert_eq!(
                    outcome,
                    Outcome::Operator {
                        code: 20,
                        cursor: Some(2)
                    }
                );
            } else {
                assert!(matches!(outcome, Outcome::Accepted { .. }));
            }
            assert_eq!(
                s.frame.controls.cursor,
                after["cursor"].as_u64().unwrap() as usize
            );
            for (id, field) in after["fields"].as_array().unwrap().iter().enumerate() {
                assert_eq!(s.frame.fields[id].exit_ready, field[3].as_bool().unwrap());
            }
            checked += 1;
        }
        assert_eq!(checked, 24);
    }
    /// F89 validates session-conditioned Home/BackTab SO handling and End's selected-field row or no-target return.
    #[test]
    fn measured_home_backtab_and_outside_end_boundaries() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-caret-boundary.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data.as_array().unwrap() {
            let cp = row["cp"].as_u64().unwrap() as u32;
            let mut s = state(row, cp);
            s.frame.controls.cursor = row["origin"].as_u64().unwrap() as usize;
            s.frame.controls.home = row["home"].as_u64().unwrap() as usize;
            let action = match row["scenario"].as_u64().unwrap() {
                0 => Key::Home,
                1 => Key::BackTab,
                _ => Key::End,
            };
            assert!(matches!(
                key(
                    &mut s.frame,
                    action,
                    cp,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .unwrap(),
                Outcome::Accepted { .. }
            ));
            assert_eq!(
                s.frame.controls.cursor,
                row["after"]["cursor"].as_u64().unwrap() as usize
            );
            for (id, field) in row["after"]["fields"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
            {
                assert_eq!(s.frame.fields[id].exit_ready, field[3].as_bool().unwrap());
            }
            checked += 1;
        }
        assert_eq!(checked, 20);
    }
    /// F90 separates valid stale-hint targets from Source's out-of-active Up results; native rejects the latter without committing its trial.
    #[test]
    fn restored_hint_uses_wide_only_arithmetic_and_rejects_outside_up() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-restored-navigation-hint.json"
        ))
        .unwrap();
        let mut valid = 0;
        let mut outside = 0;
        for row in data.as_array().unwrap() {
            let cp = row["cp"].as_u64().unwrap() as u32;
            let mut s = DisplayState::new(
                DisplayConfig {
                    ccsid: cp,
                    alternate: ScreenSize::Size27x132,
                },
                DisplayLimits::default(),
            )
            .unwrap();
            let cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            s.frame.controls.cursor = cursor;
            s.frame.controls.vertical_hint = Some(3000);
            let action = if row["key"] == 1005 {
                Key::Down
            } else {
                Key::Up
            };
            if row["outside_active_geometry"] == true {
                let mut trial = crate::datastream::transaction::Transaction::begin(&s, 0).unwrap();
                assert_eq!(
                    key(&mut trial.frame, action, cp, &s.limits, &mut trial.ledger),
                    Err(DisplayError::InvalidAddress { offset: 0 })
                );
                drop(trial);
                assert_eq!(s.frame.controls.cursor, cursor);
                assert_eq!(s.frame.controls.vertical_hint, Some(3000));
                outside += 1;
            } else {
                assert!(matches!(
                    key(
                        &mut s.frame,
                        action,
                        cp,
                        &s.limits,
                        &mut Ledger::new(s.limits, 0).unwrap()
                    )
                    .unwrap(),
                    Outcome::Accepted { .. }
                ));
                assert_eq!(
                    s.frame.controls.cursor,
                    row["after"]["cursor"].as_u64().unwrap() as usize
                );
                let hint = row["after"]["hint"].as_u64().unwrap() as usize;
                assert_eq!(
                    s.frame.controls.vertical_hint,
                    if hint == 0 { None } else { Some(hint) }
                );
                valid += 1;
            }
        }
        assert_eq!((valid, outside), (12, 4));
    }
    /// A native normal snapshot does not serialize hint: alternate runtime hint survives restoration and is interpreted under restored geometry.
    #[test]
    fn native_save_restore_preserves_current_stale_hint_without_extending_v2() {
        use crate::datastream::effects::Effect;
        for cp in [37, 939] {
            let mut s = DisplayState::new(
                DisplayConfig {
                    ccsid: cp,
                    alternate: ScreenSize::Size27x132,
                },
                DisplayLimits::default(),
            )
            .unwrap();
            s.frame.controls.cursor = 2;
            let applied = s
                .apply_record(&build_record(2, &[4, 2], RecordOptions::default()).unwrap())
                .unwrap();
            let reply = applied
                .effects
                .iter()
                .find_map(|effect| {
                    if let Effect::SendRecord(bytes) = effect {
                        Some(bytes.as_slice())
                    } else {
                        None
                    }
                })
                .unwrap();
            let restore = crate::protocol::gds::parse_record(reply)
                .unwrap()
                .data
                .to_vec();
            s.apply_record(&build_record(2, &[4, 32, 0], RecordOptions::default()).unwrap())
                .unwrap();
            assert_eq!(s.frame.cells.len(), 3564);
            s.frame.controls.vertical_hint = Some(3000);
            s.frame.controls.cursor = 2999;
            s.apply_record(&build_record(2, &restore, RecordOptions::default()).unwrap())
                .unwrap();
            assert_eq!(s.frame.cells.len(), 1920);
            assert_eq!(s.frame.controls.cursor, 2);
            assert_eq!(s.frame.controls.vertical_hint, Some(3000));
            assert!(matches!(
                key(
                    &mut s.frame,
                    Key::Down,
                    cp,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .unwrap(),
                Outcome::Accepted { .. }
            ));
            assert_eq!(s.frame.controls.cursor, if cp == 939 { 40 } else { 82 });
            assert_eq!(
                s.frame.controls.vertical_hint,
                if cp == 939 { None } else { Some(3000) }
            );
        }
    }
    /// R1: a right-adjust field cannot move the low half of a Four whose lead belongs outside its declaration; prior accepted EOF is a separate phase.
    #[test]
    fn right_adjust_refuses_a_left_boundary_inside_received_four() {
        for skip_eof in [true, false] {
            let mut s = DisplayState::new(
                DisplayConfig {
                    ccsid: 1399,
                    alternate: ScreenSize::Size24x80,
                },
                DisplayLimits::default(),
            )
            .unwrap();
            let field = [4, 64, 4, 17, 0, 8, 17, 1, 4, 29, 64, 6, 32, 0, 8];
            s.apply_record(&build_record(2, &field, RecordOptions::default()).unwrap())
                .unwrap();
            let glyph = [
                4, 17, 0, 0, 17, 1, 3, 21, 0, 12, 217, 84, 64, 0, 4, 176, 216, 64, 220, 11, 17, 1,
                8, 193,
            ];
            s.apply_record(&build_record(2, &glyph, RecordOptions::default()).unwrap())
                .unwrap();
            assert_eq!(s.frame.fields[0].spec.start, 4);
            assert_eq!(s.frame.fields[0].spec.len, 8);
            assert!(edit::four(&s.frame, 2));
            // Host nulls initially display as spaces; a real accepted EOF creates the null payload required by right adjustment.
            s.frame.controls.cursor = 8;
            assert!(matches!(
                edit::erase(
                    &mut s.frame,
                    edit::Erase::Eof,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .unwrap(),
                Outcome::Accepted { .. }
            ));
            assert!(s.frame.cells[8..12].iter().all(|cell| {
                cell.host == 0
                    && matches!(
                        cell.translated,
                        super::super::super::frame::Translated::Scalar('\0')
                            | super::super::super::frame::Translated::WireUnit(0)
                    )
            }));
            s.frame.controls.cursor = 8;
            s.frame.controls.field_exited = skip_eof;
            s.frame.fields[0].exit_ready = false;
            let before = s.frame.cells.clone();
            let ffw = s.frame.fields[0].spec.ffw;
            let master = s.frame.controls.master_mdt;
            assert_eq!(
                key(
                    &mut s.frame,
                    Key::FieldExit,
                    1399,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .unwrap(),
                Outcome::Operator {
                    code: 18,
                    cursor: None
                }
            );
            assert_eq!(s.frame.controls.cursor, 8);
            assert!(!s.frame.fields[0].exit_ready);
            assert!(edit::four(&s.frame, 2));
            if skip_eof {
                assert!(s.frame.cells == before);
                assert_eq!(s.frame.fields[0].spec.ffw, ffw);
                assert_eq!(s.frame.controls.master_mdt, master);
                assert!(s.frame.controls.field_exited);
            } else {
                assert!(s.frame.fields[0].spec.ffw.modified());
                assert!(s.frame.controls.master_mdt);
                assert!(!s.frame.controls.field_exited);
                assert!(s.frame.cells[3].input_mdt);
                for at in 2..6 {
                    let cell = s.frame.cells[at];
                    let old = before[at];
                    assert!(
                        cell.host == old.host
                            && cell.translated == old.translated
                            && cell.dbcs == old.dbcs
                            && cell.unicode == old.unicode
                            && cell.nls == old.nls
                    );
                }
                assert_eq!(s.frame.cells[7].host, 193);
                assert!(s.frame.cells[8..12].iter().all(|cell| cell.host == 0));
            }
        }
    }
    /// F91 exercises the real character completion boundary; Enter is an intent here and T8 alone performs its lock/send effects.
    #[test]
    fn measured_character_auto_enter_cursor_and_insert_ready_boundary() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-character-auto-enter.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data.as_array().unwrap() {
            let cp = row["cp"].as_u64().unwrap() as u32;
            let mut s = state(row, cp);
            if row["mode"] == 0 {
                // The plain Source setup places its cursor at the final slot after loading the initial Host bytes.
                s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
            }
            for scalar in row["seed"].as_array().unwrap() {
                let ch = char::from_u32(scalar.as_u64().unwrap() as u32).unwrap();
                assert!(matches!(
                    character(
                        &mut s.frame,
                        ch,
                        cp,
                        &s.limits,
                        &mut Ledger::new(s.limits, 0).unwrap()
                    )
                    .unwrap(),
                    Outcome::Accepted { .. }
                ));
            }
            assert_eq!(
                s.frame.controls.cursor,
                row["before"]["cursor"].as_u64().unwrap() as usize
            );
            s.frame.controls.insert_mode = row["insert"].as_bool().unwrap();
            let before = s.frame.cells.clone();
            let prior = s.frame.fields[0];
            let master = s.frame.controls.master_mdt;
            let cursor = s.frame.controls.cursor;
            let scalar = char::from_u32(row["scalar"].as_u64().unwrap() as u32).unwrap();
            let outcome = character(
                &mut s.frame,
                scalar,
                cp,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
            )
            .unwrap();
            if row["after"]["error_help_mode"] == true {
                assert_eq!(
                    outcome,
                    Outcome::Operator {
                        code: 18,
                        cursor: None
                    }
                );
                assert!(s.frame.cells == before);
                assert_eq!(s.frame.fields[0].spec, prior.spec);
                assert_eq!(s.frame.fields[0].exit_ready, prior.exit_ready);
                assert_eq!(s.frame.controls.master_mdt, master);
                assert_eq!(s.frame.controls.cursor, cursor);
            } else {
                assert_eq!(outcome, Outcome::Aid(crate::aid_keys::AidKey::Enter));
                assert_eq!(
                    s.frame.controls.cursor,
                    row["after"]["cursor"].as_u64().unwrap() as usize
                );
                assert_eq!(
                    s.frame.fields[0].exit_ready,
                    row["after"]["fields"][0][3].as_bool().unwrap()
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 32);
    }
    /// F86 distinguishes actual completion Enter intents from noncompleting FieldMark and pre-edit operator rejection.
    #[test]
    fn measured_key_auto_enter_intents_and_noncompletion_are_distinct() {
        let data: Value =
            serde_json::from_str(include_str!("../../../tests/data/display-auto-enter.json"))
                .unwrap();
        let mut checked = 0;
        for row in data.as_array().unwrap() {
            let mut s = state(row, 37);
            assert_eq!(
                s.frame.controls.cursor,
                row["before"]["cursor"].as_u64().unwrap() as usize
            );
            let before = s.frame.cells.clone();
            let prior = s.frame.fields[0];
            let master = s.frame.controls.master_mdt;
            let cursor = s.frame.controls.cursor;
            let outcome = key(
                &mut s.frame,
                action(row["key"].as_u64().unwrap()),
                37,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
            )
            .unwrap();
            if row["scenario"] == 8 && matches!(row["key"].as_u64(), Some(63696 | 63697)) {
                // F93: Source AID validation rejects only after this successful T7 intent/EOF phase; T8 owns operator20 and cursor2.
                assert_eq!(outcome, Outcome::Aid(crate::aid_keys::AidKey::Enter));
                assert_eq!(s.frame.controls.cursor, 5);
                assert!(s.frame.fields[0].spec.ffw.modified());
            } else if row["after"]["locked"] == true {
                assert_eq!(outcome, Outcome::Aid(crate::aid_keys::AidKey::Enter));
                assert_eq!(
                    s.frame.controls.cursor,
                    row["after"]["cursor"].as_u64().unwrap() as usize
                );
                assert_eq!(
                    s.frame.fields[0].exit_ready,
                    row["after"]["fields"][0][3].as_bool().unwrap()
                );
            } else if row["after"]["error_help_mode"] == true {
                assert!(
                    matches!(outcome, Outcome::Operator { .. }),
                    "scenario={} key={} ffw={} outcome={outcome:?}",
                    row["scenario"],
                    row["key"],
                    row["ffw"]
                );
                assert!(s.frame.cells == before);
                assert_eq!(s.frame.fields[0].spec, prior.spec);
                assert_eq!(s.frame.fields[0].exit_ready, prior.exit_ready);
                assert_eq!(s.frame.controls.master_mdt, master);
                assert_eq!(s.frame.controls.cursor, cursor);
            } else {
                assert_eq!(outcome, Outcome::Accepted { completion: None });
                assert_eq!(row["key"], 63698);
                assert_eq!(
                    s.frame.controls.cursor,
                    row["after"]["cursor"].as_u64().unwrap() as usize
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 120);
    }
    /// F92: explicit mandatory-fill rejection repositions the cursor without changing values, unlike Dup/FM permission refusal.
    #[test]
    fn explicit_mandatory_fill_rejection_matches_source_cursor_boundary() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-explicit-mandatory-fill.json"
        ))
        .unwrap();
        let mut checked = 0;
        for row in data.as_array().unwrap() {
            let mut s = state(row, 37);
            assert_eq!(
                s.frame.controls.cursor,
                row["before"]["cursor"].as_u64().unwrap() as usize
            );
            let before = s.frame.cells.clone();
            let spec = s.frame.fields[0].spec;
            let outcome = key(
                &mut s.frame,
                action(row["key"].as_u64().unwrap()),
                37,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
            )
            .unwrap();
            if matches!(row["key"].as_u64(), Some(63698 | 63699)) {
                assert!(matches!(outcome, Outcome::Operator { code: 25, .. }));
            } else {
                assert!(matches!(outcome, Outcome::Operator { code: 20, .. }));
            }
            assert_eq!(
                s.frame.controls.cursor,
                row["after"]["cursor"].as_u64().unwrap() as usize
            );
            assert!(s.frame.cells == before);
            assert_eq!(s.frame.fields[0].spec, spec);
            checked += 1;
        }
        assert_eq!(checked, 10);
    }
    /// F94 separates Open's allowed caret from its actual field-start control write; corrupt Unicode FM is a native whole-glyph target.
    #[test]
    fn open_controls_use_field_start_and_keep_unicode_fieldmark_whole() {
        use super::super::super::frame::{DbcsRole, Translated};
        let data: Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-open-control-start.json"
        ))
        .unwrap();
        let mut source = 0;
        let mut preserved = 0;
        for row in data.as_array().unwrap() {
            let cp = row["cp"].as_u64().unwrap() as u32;
            let mut s = state(row, cp);
            if row["seeded"] == true {
                assert!(matches!(
                    edit::character(
                        &mut s.frame,
                        '一',
                        cp,
                        &s.limits,
                        &mut Ledger::new(s.limits, 0).unwrap()
                    )
                    .unwrap(),
                    Outcome::Accepted { .. }
                ));
            }
            s.frame.controls.cursor = row["origin"].as_u64().unwrap() as usize;
            let outcome = key(
                &mut s.frame,
                action(row["key"].as_u64().unwrap()),
                cp,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
            )
            .unwrap();
            assert!(
                matches!(outcome, Outcome::Accepted { .. }),
                "cp={} unicode={} seeded={} key={} outcome={outcome:?}",
                row["cp"],
                row["unicode"],
                row["seeded"],
                row["key"]
            );
            if row["unicode"] == true && row["seeded"] == true && row["key"] == 63698 {
                assert_eq!(s.frame.controls.cursor, 3);
                assert_eq!(
                    s.frame.cells[2..10]
                        .iter()
                        .filter(|cell| matches!(
                            cell.translated,
                            Translated::Scalar(';') | Translated::WireUnit(59)
                        ))
                        .count(),
                    1
                );
                for at in 2..10 {
                    if s.frame.cells[at].dbcs == DbcsRole::Lead {
                        assert!(edit::pair(&s.frame, at));
                    }
                    if s.frame.cells[at].dbcs == DbcsRole::Trail {
                        assert!(at > 0 && edit::pair(&s.frame, at - 1));
                    }
                }
                assert!(!s.frame.cells[2..10].iter().any(|cell| matches!(
                    cell.translated,
                    Translated::Scalar('一') | Translated::WireUnit(0x4e00)
                )));
                preserved += 1;
            } else {
                host(&s, &row["after"]["HostPlane"]);
                assert_eq!(
                    s.frame.controls.cursor,
                    row["after"]["cursor"].as_u64().unwrap() as usize
                );
                assert_eq!(
                    s.frame.fields[0].exit_ready,
                    row["after"]["fields"][0][3].as_bool().unwrap()
                );
                source += 1;
            }
        }
        assert_eq!((source, preserved), (28, 4));
    }
    /// F84: Unicode Pure Dup reevaluates the extent under wide controls and grows to all declared pairs without copying a partial old tail.
    #[test]
    fn measured_unicode_pure_dup_reaches_its_new_complete_extent() {
        let data: Value =
            serde_json::from_str(include_str!("../../../tests/data/display-wide-dup.json"))
                .unwrap();
        let mut checked = 0;
        for row in data.as_array().unwrap() {
            if row["unicode"] != true || row["mode"] != 1 || row["key"] != 63699 {
                continue;
            }
            let cp = row["cp"].as_u64().unwrap() as u32;
            let mut s = state(row, cp);
            assert!(matches!(
                edit::character(
                    &mut s.frame,
                    '一',
                    cp,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .unwrap(),
                Outcome::Accepted { .. }
            ));
            assert_eq!(
                s.frame.controls.cursor,
                row["before"]["cursor"].as_u64().unwrap() as usize
            );
            assert!(matches!(
                key(
                    &mut s.frame,
                    Key::Dup,
                    cp,
                    &s.limits,
                    &mut Ledger::new(s.limits, 0).unwrap()
                )
                .unwrap(),
                Outcome::Accepted { .. }
            ));
            host(&s, &row["after"]["HostPlane"]);
            assert_eq!(
                s.frame.controls.cursor,
                row["after"]["cursor"].as_u64().unwrap() as usize
            );
            assert_eq!(
                s.frame.fields[0].exit_ready,
                row["after"]["fields"][0][3].as_bool().unwrap()
            );
            for at in [2, 4, 6, 8] {
                assert!(edit::pair(&s.frame, at));
            }
            checked += 1;
        }
        assert_eq!(checked, 8);
    }
    /// F82/D36: receiving CF or IC retains the live hint; both CU geometries clear it even when the old hint is outside the new geometry.
    #[test]
    fn receive_format_and_cursor_keep_hint_but_each_clear_unit_discards_it() {
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size27x132,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let apply = |state: &mut DisplayState, body: &[u8]| {
            state
                .apply_record(&build_record(2, body, RecordOptions::default()).unwrap())
                .unwrap();
        };
        apply(&mut s, &[4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 32, 0, 4]);
        s.frame.controls.vertical_hint = Some(83);
        apply(&mut s, &[4, 80]);
        assert!(s.frame.fields.is_empty());
        assert_eq!(s.frame.controls.vertical_hint, Some(83));
        apply(&mut s, &[4, 17, 0, 8, 19, 1, 9]);
        assert_eq!(s.frame.controls.vertical_hint, Some(83));
        apply(&mut s, &[4, 64]);
        assert_eq!(s.frame.controls.vertical_hint, None);
        assert_eq!(s.frame.cells.len(), 1920);
        s.frame.controls.vertical_hint = Some(3000);
        apply(&mut s, &[4, 32, 0]);
        assert_eq!(s.frame.controls.vertical_hint, None);
        assert_eq!(s.frame.cells.len(), 3564);
        s.frame.controls.vertical_hint = Some(3000);
        apply(&mut s, &[4, 64]);
        assert_eq!(s.frame.controls.vertical_hint, None);
        assert_eq!(s.frame.cells.len(), 1920);
    }
}
