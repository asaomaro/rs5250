//! Pointer events map to the host's closed IDs inside the current display transaction.

use super::{InputAction, PointerButton, PointerPhase, edit::Outcome, navigation};
use crate::datastream::{
    DisplayConfig, error::DisplayError, limits::DisplayLimits, mouse::Pair, reply::ReplyAid,
    transaction::Transaction,
};

fn event_id(button: PointerButton, phase: PointerPhase, shifted: bool) -> usize {
    let base = match button {
        PointerButton::Left => 0,
        PointerButton::Right => 3,
        PointerButton::Middle => 6,
    };
    let offset = match phase {
        PointerPhase::Press => 1,
        PointerPhase::Click => 2,
        PointerPhase::DoubleClick => 3,
    };
    base + offset + 9 * usize::from(shifted)
}

/// Movement and AID effects stay in the same candidate as the first position and the marker.
pub(super) fn dispatch(
    trial: &mut Transaction,
    action: InputAction,
    config: DisplayConfig,
    limits: &DisplayLimits,
) -> Result<(Outcome, bool), DisplayError> {
    let InputAction::Pointer {
        row,
        column,
        button,
        phase,
        shifted,
    } = action
    else {
        return Err(DisplayError::InvalidFrame);
    };
    let idle = (Outcome::Accepted { completion: None }, false);
    if trial.aux.sysreq.is_some() {
        return Ok(idle);
    }
    let id = event_id(button, phase, shifted);
    let current = trial.frame.mouse.pair;
    let definition = match current {
        Some(pair) if usize::from(pair.definition.second) == id => Some(pair.definition),
        Some(_) => None,
        None => trial.frame.mouse.definitions[id],
    };
    let Some(definition) = definition else {
        return Ok(idle);
    };
    let previous_cursor = trial.frame.controls.cursor;
    let position = if phase == PointerPhase::Press {
        trial.frame.geometry.position(row, column)?
    } else {
        let moved = navigation::key(
            &mut trial.frame,
            navigation::Key::MoveTo { row, col: column },
            config.ccsid,
            limits,
            &mut trial.ledger,
        )?;
        if !matches!(moved, Outcome::Accepted { .. }) {
            return Ok((moved, false));
        }
        trial.frame.controls.cursor
    };

    if current.is_none() && definition.paired() {
        trial.frame.mouse.pair = Some(Pair {
            definition,
            first: position,
            previous_cursor,
        });
        if definition.marker() {
            trial.frame.mouse.marker = Some(position);
        }
        return Ok((
            Outcome::Accepted { completion: None },
            phase != PointerPhase::Press,
        ));
    }

    trial.frame.mouse.pair = None;
    if current.is_some() && definition.marker() {
        trial.frame.mouse.marker = None;
    }
    trial.frame.controls.cursor = if definition.move_cursor() {
        position
    } else {
        current.map_or(previous_cursor, |pair| pair.previous_cursor)
    };
    let first = current.map(|pair| pair.first);
    Ok((
        Outcome::HostAid(ReplyAid::Pointer {
            code: definition.aid,
            first,
        }),
        true,
    ))
}
