//! Pointer events map to the host's closed IDs inside the current display transaction.

use std::time::{Duration, Instant};

use super::{
    InputAction, PointerButton, PointerPhase, aid,
    edit::{self, Outcome},
    gui, navigation,
};
use crate::datastream::{
    DisplayConfig,
    effects::PendingAidId,
    error::DisplayError,
    limits::DisplayLimits,
    mouse::{Delayed, LockedAid, Pair},
    reply::ReplyAid,
    transaction::Transaction,
};
use crate::screen::error::ScreenResource as R;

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

/// Locked input reserves only the first eligible single AID, with no pointer movement (programmable-mouse F4/F9).
pub(super) fn queue_while_locked(
    trial: &mut Transaction,
    action: InputAction,
    origin: PendingAidId,
) -> Result<bool, DisplayError> {
    let InputAction::Pointer {
        row,
        column,
        button,
        phase,
        shifted,
    } = action
    else {
        return Ok(false);
    };
    let frame = &mut trial.frame;
    if trial.aux.sysreq.is_some() || frame.mouse.pair.is_some() || frame.mouse.locked_aid.is_some()
    {
        return Ok(false);
    }
    let id = event_id(button, phase, shifted);
    let Some(definition) = frame.mouse.definitions[id].filter(|entry| entry.queues_while_locked())
    else {
        return Ok(false);
    };
    if button == PointerButton::Left && phase == PointerPhase::Press && !shifted {
        let at = frame.geometry.position(row, column)?;
        if gui::pointer_target(frame, at, true, &mut trial.ledger)?.is_some() {
            return Ok(false);
        }
    }
    frame.mouse.locked_aid = Some(LockedAid {
        code: definition.aid,
        origin,
    });
    Ok(true)
}

/// A keyboard unlock releases the retained AID against the current cursor and READ (programmable-mouse F4).
pub(in crate::datastream) fn release_locked_aid(
    trial: &mut Transaction,
    config: DisplayConfig,
    limits: &DisplayLimits,
) -> Result<(), DisplayError> {
    if trial.aux.sysreq.is_some() {
        return Ok(());
    }
    let Some(LockedAid { code, origin }) = trial.frame.mouse.locked_aid else {
        return Ok(());
    };
    // An unlock without READ cannot replace a keyboard AID already held for READ (programmable-mouse F12).
    if trial.frame.controls.pending_aid != 0 {
        trial.frame.controls.keyboard_locked = true;
        return Ok(());
    }
    trial.frame.mouse.locked_aid = None;
    send_retained(
        trial,
        ReplyAid::Pointer { code, first: None },
        origin,
        config,
        limits,
    )
}

pub(super) fn send_retained(
    trial: &mut Transaction,
    reply: ReplyAid,
    origin: PendingAidId,
    config: DisplayConfig,
    limits: &DisplayLimits,
) -> Result<(), DisplayError> {
    let (outcome, _) = aid::send_code(
        trial,
        reply,
        aid::Origin::RetainedPointer(origin),
        config,
        limits,
    )?;
    match outcome {
        Outcome::Accepted { .. } => Ok(()),
        Outcome::Operator { code, cursor } => {
            if let Some(at) = cursor {
                trial.frame.controls.cursor = at;
            }
            aid::operator(trial, code, config.ccsid, limits)
        }
        _ => Err(DisplayError::InvalidFrame),
    }
}

pub(super) struct EventClock {
    pub(super) now: Instant,
    pub(super) interval: Duration,
    pub(super) origin: PendingAidId,
}

/// Movement and AID effects stay in the same candidate as the first position and the marker.
pub(super) fn dispatch(
    trial: &mut Transaction,
    action: InputAction,
    clock: EventClock,
    config: DisplayConfig,
    limits: &DisplayLimits,
) -> Result<(Outcome, bool, Option<usize>), DisplayError> {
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
    let idle = (Outcome::Accepted { completion: None }, false, None);
    let at = trial.frame.geometry.position(row, column)?;
    let plain_left = button == PointerButton::Left && !shifted;
    let plain_click = plain_left && phase == PointerPhase::Click;
    if trial.aux.sysreq.is_some() {
        return if plain_click {
            finish_click(trial, at, None, config, limits)
        } else {
            Ok(idle)
        };
    }
    if plain_left
        && phase != PointerPhase::DoubleClick
        && let Some(hit) = gui::pointer_target(
            &trial.frame,
            at,
            phase == PointerPhase::Press,
            &mut trial.ledger,
        )?
    {
        if phase == PointerPhase::Press {
            return Ok(idle);
        }
        let (outcome, caret) = gui::pointer_click(trial, hit, at, config, limits)?;
        return Ok((outcome, true, caret));
    }
    if plain_click
        && has_gui(trial)?
        && let Some((field, _)) = edit::field_at(&trial.frame, at, &mut trial.ledger)?
        && let Some(code) = trial.frame.fields[field].pointer_aid
    {
        return finish_click(trial, at, Some(code.get()), config, limits);
    }
    let id = event_id(button, phase, shifted);
    let current = trial.frame.mouse.pair;
    let (definition, completed, replacing) = match current {
        Some(pair) if usize::from(pair.definition.second) == id => {
            (Some(pair.definition), Some(pair), false)
        }
        Some(pair)
            if double_of(pair.event, id)
                && pair.replace_until.is_some_and(|until| clock.now <= until)
                && trial.frame.mouse.definitions[id].is_some() =>
        {
            (trial.frame.mouse.definitions[id], None, true)
        }
        Some(_) => (None, None, false),
        None => (trial.frame.mouse.definitions[id], None, false),
    };
    let Some(definition) = definition else {
        return if plain_click {
            let cancel = gui::pointer_cancel_aid(&trial.frame, &mut trial.ledger)?;
            finish_click(trial, at, cancel, config, limits)
        } else {
            Ok(idle)
        };
    };
    let previous_cursor = trial.frame.controls.cursor;
    let position = if phase == PointerPhase::Press {
        at
    } else {
        let moved = move_click(trial, at, config, limits)?;
        if !matches!(moved, Outcome::Accepted { .. }) {
            return Ok((moved, false, None));
        }
        trial.frame.controls.cursor
    };

    if completed.is_none() && definition.paired() {
        if trial
            .frame
            .mouse
            .delayed
            .is_some_and(|waiting| double_of(waiting.event, id))
        {
            trial.frame.mouse.delayed = None;
        }
        if replacing && current.is_some_and(|pair| pair.definition.marker()) {
            trial.frame.mouse.marker = None;
        }
        trial.frame.mouse.pair = Some(Pair {
            definition,
            first: position,
            previous_cursor,
            event: id,
            replace_until: (phase == PointerPhase::Click)
                .then(|| clock.now.checked_add(clock.interval))
                .flatten(),
        });
        if definition.marker() {
            trial.frame.mouse.marker = Some(position);
        }
        return Ok((
            Outcome::Accepted { completion: None },
            phase != PointerPhase::Press,
            None,
        ));
    }

    trial.frame.mouse.pair = None;
    // Any newly recognized AID takes the single timer slot (programmable-mouse F13).
    trial.frame.mouse.delayed = None;
    let event = completed.map_or(id, |pair| pair.event);
    let first = completed.map(|pair| pair.first);
    let erase_marker = current.is_some_and(|pair| pair.definition.marker());
    let cursor = if definition.move_cursor() {
        position
    } else {
        completed.map_or(previous_cursor, |pair| pair.previous_cursor)
    };
    if let Some(double) = double_id(event)
        && trial.frame.mouse.definitions[double].is_some()
        && let Some(due) = clock.now.checked_add(clock.interval)
    {
        trial.frame.mouse.delayed = Some(Delayed {
            due,
            origin: clock.origin,
            event,
            code: definition.aid,
            cursor,
            first,
            erase_marker,
        });
        return Ok((
            Outcome::Accepted { completion: None },
            phase != PointerPhase::Press,
            None,
        ));
    }
    if erase_marker {
        trial.frame.mouse.marker = None;
    }
    trial.frame.controls.cursor = cursor;
    Ok((
        Outcome::HostAid(ReplyAid::Pointer {
            code: definition.aid,
            first,
        }),
        true,
        None,
    ))
}

fn double_id(event: usize) -> Option<usize> {
    match (event - 1) % 3 {
        0 => Some(event + 2),
        1 => Some(event + 1),
        _ => None,
    }
}

fn double_of(event: usize, candidate: usize) -> bool {
    double_id(event) == Some(candidate)
}

fn has_gui(trial: &mut Transaction) -> Result<bool, DisplayError> {
    trial
        .ledger
        .screen
        .charge(R::Work, trial.frame.selections.fields.len())?;
    Ok(!trial.frame.windows.items.is_empty()
        || !trial.frame.selections.scrollbars.is_empty()
        || trial.frame.selections.fields.iter().any(|field| field.live))
}

/// The absolute click path and MoveTo share departure checks and wide-cell correction.
pub(super) fn move_click(
    trial: &mut Transaction,
    at: usize,
    config: DisplayConfig,
    limits: &DisplayLimits,
) -> Result<Outcome, DisplayError> {
    let (row, col) = trial.frame.geometry.row_col(at)?;
    navigation::key(
        &mut trial.frame,
        navigation::Key::MoveTo { row, col },
        config.ccsid,
        limits,
        &mut trial.ledger,
    )
}

fn finish_click(
    trial: &mut Transaction,
    at: usize,
    aid: Option<u8>,
    config: DisplayConfig,
    limits: &DisplayLimits,
) -> Result<(Outcome, bool, Option<usize>), DisplayError> {
    let mut moved = move_click(trial, at, config, limits)?;
    let processed = matches!(moved, Outcome::Accepted { .. });
    if processed && let Some(code) = aid {
        moved = Outcome::HostAid(ReplyAid::Key(code));
    }
    Ok((moved, processed, None))
}
