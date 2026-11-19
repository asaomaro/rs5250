//! Selection input visits the committed physical layout and uses the same edit and AID candidate.

use super::{
    ChoiceAction, InputAction as A, InputKey as K, ScrollbarTarget, edit::Outcome, mouse,
    navigation,
};
use crate::{
    aid_keys::AidKey,
    datastream::{
        DisplayConfig,
        error::DisplayError,
        frame::Frame,
        limits::{DisplayLimits, Ledger},
        reply::ReplyAid,
        scrollbar,
        selection::{ChoiceKeys, SelectionField, command_keys, paint::redraw_scrollbar, redraw},
        text,
        transaction::{HostFormat, Transaction},
    },
    protocol::constants::aid,
    screen::{
        error::ScreenResource as R,
        scrollbar::ScreenScrollbar,
        selection::{ScreenChoice, SelectionFocus, SelectionKind},
    },
};

const ACCEPTED: Outcome = Outcome::Accepted { completion: None };

fn invalid() -> DisplayError {
    DisplayError::InvalidAddress { offset: 0 }
}

fn visible_field(frame: &Frame, field: usize) -> Option<(usize, &SelectionField)> {
    frame
        .selections
        .fields
        .iter()
        .enumerate()
        .filter(|(_, field)| field.live)
        .nth(field)
}

fn visible_choice(field: &SelectionField, choice: usize) -> Option<(usize, &ScreenChoice)> {
    field
        .choices
        .iter()
        .enumerate()
        .filter_map(|(index, slot)| slot.as_ref().map(|slot| (index, slot)))
        .nth(choice)
}

fn scroll_target(frame: &Frame, target: ScrollbarTarget) -> Option<(usize, ScreenScrollbar)> {
    match target {
        ScrollbarTarget::Standalone(index) => frame
            .selections
            .scrollbars
            .get(index)
            .map(|bar| (index, bar.view)),
        ScrollbarTarget::Attached(field) => {
            let (index, field) = visible_field(frame, field)?;
            Some((
                index,
                scrollbar::attached_view(field.registered_scrollbar()?),
            ))
        }
    }
}

/// Validate public indexes before opening a continuation candidate, just like MoveTo.
pub(super) fn validate(frame: &Frame, action: A) -> Result<(), DisplayError> {
    match action {
        A::Choose { field, choice, .. } => visible_field(frame, field)
            .and_then(|(_, field)| visible_choice(field, choice))
            .map(|_| ())
            .ok_or_else(invalid),
        A::SelectionScroll { field, row } => visible_field(frame, field)
            .and_then(|(_, field)| field.registered_scrollbar())
            .filter(|bar| row < usize::from(bar.rows))
            .map(|_| ())
            .ok_or_else(invalid),
        A::ScrollbarClick { bar, offset } => frame
            .selections
            .scrollbars
            .get(bar)
            .filter(|bar| offset < usize::from(bar.view.span))
            .map(|_| ())
            .ok_or_else(invalid),
        A::ScrollbarDrag { target, from, to } => scroll_target(frame, target)
            .filter(|(_, bar)| {
                to < usize::from(bar.span) && scrollbar::can_drag(*bar, from, frame.geometry.cols())
            })
            .map(|_| ())
            .ok_or_else(invalid),
        _ => Ok(()),
    }
}

fn focus_at(
    frame: &Frame,
    at: usize,
    ledger: &mut Ledger,
) -> Result<Option<SelectionFocus>, DisplayError> {
    let pitch = frame.geometry.cols();
    for (field_index, field) in frame.selections.fields.iter().enumerate().rev() {
        ledger.screen.charge(R::Work, 1)?;
        let (first, last) = field.bounds();
        if !field.live || at + pitch < first || at > last.saturating_add(pitch) {
            continue;
        }
        for (choice, slot) in field.choices.iter().enumerate() {
            ledger.screen.charge(R::Work, 1)?;
            let Some(slot) = slot else { continue };
            let marker = 2 * usize::from(
                field.operands[4] & 0xf0 == 0
                    && matches!(
                        field.kind,
                        SelectionKind::SingleChoice | SelectionKind::MultipleChoice
                    ),
            );
            let first = slot.origin.saturating_sub(marker);
            let end = slot.text_start + usize::from(slot.text_length);
            if slot.cursorable && (first..=end).contains(&at) {
                return Ok(Some(SelectionFocus {
                    field: field_index,
                    choice,
                }));
            }
        }
    }
    Ok(None)
}

pub(super) enum PointerTarget {
    Bar(ScrollbarTarget, usize),
    Choice(usize),
    ScrollbarBorder,
}

/// The unshifted left button resolves its existing controls before a programmed definition (programmable-mouse F5).
pub(super) fn pointer_target(
    frame: &Frame,
    at: usize,
    press: bool,
    ledger: &mut Ledger,
) -> Result<Option<PointerTarget>, DisplayError> {
    let pitch = frame.geometry.cols();
    for (index, entry) in frame.selections.scrollbars.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        if let Some(offset) = scrollbar::click_offset(entry.view, at, pitch) {
            return Ok(Some(PointerTarget::Bar(
                ScrollbarTarget::Standalone(index),
                offset,
            )));
        }
        if press && scrollbar::covers(entry.view, frame.geometry, at) {
            return Ok(Some(PointerTarget::ScrollbarBorder));
        }
    }
    let mut visible = 0;
    for (index, field) in frame.selections.fields.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        if !field.live {
            continue;
        }
        if let Some(bar) = field.registered_scrollbar()
            && let Some(offset) = scrollbar::click_offset(scrollbar::attached_view(bar), at, pitch)
        {
            return Ok(Some(PointerTarget::Bar(
                ScrollbarTarget::Attached(visible),
                offset,
            )));
        }
        let (first, last) = field.bounds();
        if (first..=last).contains(&at) && (first % pitch..=last % pitch).contains(&(at % pitch)) {
            return Ok(Some(PointerTarget::Choice(index)));
        }
        visible += 1;
    }
    Ok(None)
}

/// Selection clicks share the space action. A no-move flag restores the caret after any immediate AID.
pub(super) fn pointer_click(
    trial: &mut Transaction,
    target: PointerTarget,
    at: usize,
    config: DisplayConfig,
    limits: &DisplayLimits,
) -> Result<(Outcome, Option<usize>), DisplayError> {
    let field = match target {
        PointerTarget::Bar(ScrollbarTarget::Standalone(index), offset) => {
            return Ok((click_bar(trial, index, offset)?, None));
        }
        PointerTarget::Bar(ScrollbarTarget::Attached(index), offset) => {
            let previous = trial.frame.controls.cursor;
            let moved = mouse::move_click(trial, at, config, limits)?;
            if !matches!(moved, Outcome::Accepted { .. }) {
                return Ok((moved, None));
            }
            trial.frame.controls.cursor = previous;
            return Ok((spin(trial, index, offset)?, None));
        }
        PointerTarget::Choice(field) => field,
        PointerTarget::ScrollbarBorder => return Ok((ACCEPTED, None)),
    };
    let previous = trial.frame.controls.cursor;
    let moved = mouse::move_click(trial, at, config, limits)?;
    if !matches!(moved, Outcome::Accepted { .. }) {
        return Ok((moved, None));
    }
    let Some(focus) = focus_at(&trial.frame, trial.frame.controls.cursor, &mut trial.ledger)?
        .filter(|focus| focus.field == field)
    else {
        trial.frame.controls.cursor = previous;
        return Ok((
            Outcome::Operator {
                code: 132,
                cursor: None,
            },
            None,
        ));
    };
    let slot = choice_at(&trial.frame, focus)?;
    let keep = trial.frame.selections.fields[field].operands[1] & 2 != 0;
    let result = dispatch(trial, A::Character(' '), config)?.ok_or(DisplayError::InvalidFrame)?;
    let final_pos = if keep { previous } else { slot.text_start };
    Ok((result, Some(final_pos)))
}

/// Cancel AID is owned by the focused pull-down selection, and a click on a control is handled before this fallback.
pub(super) fn pointer_cancel_aid(
    frame: &Frame,
    ledger: &mut Ledger,
) -> Result<Option<u8>, DisplayError> {
    let Some(focus) = focus_at(frame, frame.controls.cursor, ledger)? else {
        return Ok(None);
    };
    let owner = &frame.selections.fields[focus.field];
    let code = owner.operands[15];
    Ok((matches!(owner.operands[3], 0x31 | 0x32 | 0x51) && code != 0).then_some(code))
}

pub(super) fn refresh_focus(trial: &mut Transaction, ccsid: u32) -> Result<(), DisplayError> {
    if trial.aux.sysreq.is_some() {
        return Ok(());
    }
    let next = focus_at(&trial.frame, trial.frame.controls.cursor, &mut trial.ledger)?;
    let old = std::mem::replace(&mut trial.frame.selections.focus, next);
    if old == next {
        return Ok(());
    }
    if let Some(focus) = old {
        redraw(&mut trial.frame, focus.field, ccsid, &mut trial.ledger)?;
    }
    if let Some(focus) = next.filter(|focus| old.is_none_or(|old| old.field != focus.field)) {
        redraw(&mut trial.frame, focus.field, ccsid, &mut trial.ledger)?;
    }
    Ok(())
}

pub(in crate::datastream) fn set_host_focus(
    frame: &mut Frame,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    frame.selections.focus = focus_at(frame, frame.controls.cursor, ledger)?;
    Ok(())
}

pub(in crate::datastream) fn first_position(
    frame: &Frame,
    ledger: &mut Ledger,
) -> Result<Option<usize>, DisplayError> {
    for field in &frame.selections.fields {
        ledger.screen.charge(R::Work, 1)?;
        if field.live {
            ledger.screen.charge(R::Work, field.choices.len())?;
            if let Some(slot) = field.choices.iter().flatten().find(|slot| slot.cursorable) {
                return Ok(Some(slot.text_start));
            }
        }
    }
    Ok(None)
}

pub(super) fn tab_candidate(
    frame: &Frame,
    cursor: usize,
    backward: bool,
    ledger: &mut Ledger,
) -> Result<Option<usize>, DisplayError> {
    let current = focus_at(frame, cursor, ledger)?;
    let mut best = None;
    let mut same_field = None;
    let count = frame.geometry.len();
    let distance = |at: usize| {
        if backward {
            (count + cursor - at) % count
        } else {
            (count + at - cursor) % count
        }
    };
    for (index, field) in frame.selections.fields.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        if !field.live {
            continue;
        }
        ledger.screen.charge(R::Work, field.choices.len())?;
        let mut choices = field
            .choices
            .iter()
            .flatten()
            .filter(|slot| slot.cursorable);
        let slot = if backward {
            choices.next_back()
        } else {
            choices.next()
        };
        if current.is_some_and(|focus| focus.field == index) {
            same_field = slot.map(|slot| slot.text_start);
            continue;
        }
        if let Some(slot) = slot
            && best.is_none_or(|target| distance(slot.text_start) < distance(target))
        {
            best = Some(slot.text_start);
        }
    }
    Ok(best.or(same_field))
}

fn enabled(slot: ScreenChoice) -> bool {
    slot.available && slot.cursorable
}

fn choice_at(frame: &Frame, focus: SelectionFocus) -> Result<ScreenChoice, DisplayError> {
    frame.selections.fields[focus.field].choices[focus.choice].ok_or(DisplayError::InvalidFrame)
}

fn action_aid(keys: ChoiceKeys) -> Outcome {
    Outcome::HostAid(ReplyAid::Key(if keys.aid == 0 {
        aid::ENTER
    } else {
        keys.aid
    }))
}

fn alter(
    trial: &mut Transaction,
    focus: SelectionFocus,
    selected: bool,
    preserve_others: bool,
    ccsid: u32,
) -> Result<Outcome, DisplayError> {
    if !enabled(choice_at(&trial.frame, focus)?) {
        return Ok(Outcome::Operator {
            code: 132,
            cursor: None,
        });
    }
    let field = &mut trial.frame.selections.fields[focus.field];
    trial.ledger.screen.charge(R::Work, field.choices.len())?;
    if field.kind != SelectionKind::MultipleChoice && !preserve_others {
        for (index, choice) in field.choices.iter_mut().enumerate() {
            if let Some(choice) = choice.as_mut().filter(|choice| choice.cursorable) {
                choice.selected = index == focus.choice && selected;
            }
        }
    } else if let Some(choice) = &mut field.choices[focus.choice] {
        choice.selected = selected;
    }
    field.mdt = true;
    trial.frame.controls.master_mdt = true;
    redraw(&mut trial.frame, focus.field, ccsid, &mut trial.ledger)?;
    Ok(ACCEPTED)
}

fn spin(trial: &mut Transaction, field: usize, row: usize) -> Result<Outcome, DisplayError> {
    trial
        .ledger
        .screen
        .charge(R::Work, trial.frame.selections.fields.len())?;
    let (index, owner) = visible_field(&trial.frame, field).ok_or_else(invalid)?;
    let bar = owner.registered_scrollbar().ok_or_else(invalid)?;
    let view = scrollbar::attached_view(bar);
    if let Some(step) = scrollbar::click(view, row) {
        let field = &mut trial.frame.selections.fields[index];
        field.scroll_increment = step.amount;
        field.mdt = true;
        trial.frame.controls.master_mdt = true;
        Ok(Outcome::HostAid(ReplyAid::Key(step.aid)))
    } else {
        Ok(ACCEPTED)
    }
}

fn click_bar(
    trial: &mut Transaction,
    index: usize,
    offset: usize,
) -> Result<Outcome, DisplayError> {
    let bar = trial.frame.selections.scrollbars[index].view;
    let Some(at) = scrollbar::click_cell(bar, offset, trial.frame.geometry.cols()) else {
        return Ok(ACCEPTED);
    };
    let moved = scroll_cursor(trial, at, at, bar.moves_cursor)?;
    if !matches!(moved, Outcome::Accepted { .. }) {
        return Ok(moved);
    }
    if let Some(step) = scrollbar::click(bar, offset) {
        let target = &mut trial.frame.selections.scrollbars[index];
        target.mdt = true;
        target.increment = step.amount;
        trial.frame.controls.master_mdt = true;
        Ok(Outcome::HostAid(ReplyAid::Key(step.aid)))
    } else {
        Ok(ACCEPTED)
    }
}

fn scroll_cursor(
    trial: &mut Transaction,
    release_at: usize,
    final_at: usize,
    moves_cursor: bool,
) -> Result<Outcome, DisplayError> {
    let old = trial.frame.controls.cursor;
    let moved =
        navigation::selection_move(&mut trial.frame, K::Tab, release_at, &mut trial.ledger)?;
    if matches!(moved, Outcome::Accepted { .. }) {
        trial.frame.controls.cursor = if moves_cursor { final_at } else { old };
    }
    Ok(moved)
}

fn drag_bar(
    trial: &mut Transaction,
    target: ScrollbarTarget,
    to: usize,
    ccsid: u32,
) -> Result<Outcome, DisplayError> {
    let (index, mut bar) = scroll_target(&trial.frame, target).ok_or_else(invalid)?;
    if matches!(target, ScrollbarTarget::Attached(_)) {
        trial
            .ledger
            .screen
            .charge(R::Work, trial.frame.selections.fields.len())?;
    }
    let pitch = trial.frame.geometry.cols();
    let release_at = scrollbar::coordinate(bar, to, pitch);
    let (thumb, step) = scrollbar::drag(bar, release_at, pitch);
    let moved = scroll_cursor(
        trial,
        release_at,
        scrollbar::coordinate(bar, usize::from(thumb), pitch),
        bar.moves_cursor,
    )?;
    if !matches!(moved, Outcome::Accepted { .. }) {
        return Ok(moved);
    }
    // A completed drag repaints even without movement. A partial restore may have left
    // the physical cells empty although the bar is registered (F19).
    bar.thumb_offset = thumb;
    match target {
        ScrollbarTarget::Standalone(_) => {
            let entry = &mut trial.frame.selections.scrollbars[index];
            entry.view = bar;
            if let Some(step) = &step {
                entry.mdt = true;
                entry.increment = step.amount;
            }
            scrollbar::draw(&mut trial.frame, bar, ccsid, &mut trial.ledger)?;
        }
        ScrollbarTarget::Attached(_) => {
            let entry = &mut trial.frame.selections.fields[index];
            let attached = entry.scrollbar.as_mut().ok_or_else(invalid)?;
            attached.thumb_offset = thumb;
            let attached = *attached;
            if let Some(step) = &step {
                entry.scrollbar_mdt = true;
                entry.scroll_increment = step.amount;
            }
            redraw_scrollbar(&mut trial.frame, attached, ccsid, &mut trial.ledger)?;
        }
    }
    if let Some(step) = step {
        trial.frame.controls.master_mdt = true;
        Ok(Outcome::HostAid(ReplyAid::Key(step.aid)))
    } else {
        Ok(ACCEPTED)
    }
}

fn step(
    trial: &mut Transaction,
    focus: SelectionFocus,
    key: K,
    config: DisplayConfig,
) -> Result<Option<Outcome>, DisplayError> {
    let keys = keys(trial, focus, config.ccsid)?;
    let frame = &trial.frame;
    let field = &frame.selections.fields[focus.field];
    let slot = choice_at(frame, focus)?;
    let (mask, aid) = match key {
        K::Up => (0x40, aid::PAGE_UP),
        K::Down => (0x20, aid::PAGE_DOWN),
        K::Left => (0x10, 0xd9),
        K::Right => (0x08, 0xda),
        _ => (0, 0),
    };
    if keys.arrows & mask != 0 {
        return Ok(Some(Outcome::HostAid(ReplyAid::Key(aid))));
    }
    let pitch = frame.geometry.cols();
    let row = slot.origin / pitch;
    let col = slot.origin % pitch;
    let advancing = matches!(key, K::Tab | K::BackTab);
    if advancing && field.operands[1] & 8 == 0 {
        return Ok(None);
    }
    trial.ledger.screen.charge(R::Work, field.choices.len())?;
    let wrap = !advancing && field.operands[1] & 4 != 0;
    let mut candidates = field
        .choices
        .iter()
        .flatten()
        .filter(|choice| choice.cursorable);
    let target = match key {
        K::Right => candidates
            .find(|choice| choice.origin > slot.origin && (wrap || choice.origin / pitch == row)),
        K::Left => candidates
            .rfind(|choice| choice.origin < slot.origin && (wrap || choice.origin / pitch == row)),
        K::Down => {
            candidates.find(|choice| choice.origin > slot.origin && choice.origin % pitch == col)
        }
        K::Up => {
            candidates.rfind(|choice| choice.origin < slot.origin && choice.origin % pitch == col)
        }
        K::Tab => candidates.find(|choice| choice.origin > slot.origin),
        K::BackTab => candidates.rfind(|choice| choice.origin < slot.origin),
        _ => None,
    }
    .map(|choice| choice.text_start);
    let target = if target.is_none() && wrap {
        // At the vertical boundary ACS continues in the adjacent column (F19).
        let width = usize::from(field.operands[11]);
        let column = focus.choice % width;
        let count = field.choices.len();
        let mut indexes = 0..count;
        let visible = |index: usize| {
            field.choices[index]
                .as_ref()
                .filter(|choice| choice.cursorable)
        };
        trial.ledger.screen.charge(R::Work, count)?;
        match key {
            K::Right => indexes.find_map(visible),
            K::Left => indexes.rev().find_map(visible),
            K::Down => indexes
                .filter(|index| index % width == (column + 1) % width)
                .find_map(visible),
            K::Up => indexes
                .rev()
                .filter(|index| index % width == (column + width - 1) % width)
                .find_map(visible),
            _ => None,
        }
        .map(|choice| choice.text_start)
    } else {
        target
    };
    let (first, last) = field.bounds();
    let target = target.or_else(|| match key {
        K::Left => {
            Some((row * pitch + first % pitch + frame.geometry.len() - 1) % frame.geometry.len())
        }
        K::Right => Some((row * pitch + last % pitch + 1) % frame.geometry.len()),
        _ => None,
    });
    target
        .map(|at| navigation::selection_move(&mut trial.frame, key, at, &mut trial.ledger))
        .transpose()
}

fn keys(
    trial: &mut Transaction,
    focus: SelectionFocus,
    ccsid: u32,
) -> Result<ChoiceKeys, DisplayError> {
    Ok(command_keys(
        &trial.frame.selections.fields[focus.field],
        Some(focus.choice),
        None,
        trial.frame.geometry,
        ccsid,
        &mut trial.ledger,
    )?
    .map_or_else(ChoiceKeys::default, |(_, keys)| keys))
}

/// Erase Input clears choices globally without changing the selection MDT bits (F25).
pub(super) fn erase_input(
    trial: &mut Transaction,
    cursor: usize,
    ccsid: u32,
) -> Result<Outcome, DisplayError> {
    // The temporary PS table has no selection format until a network RESTORE rebinds it.
    if trial.aux.sysreq.is_some() && !matches!(trial.aux.host, HostFormat::Current) {
        return Ok(ACCEPTED);
    }
    let automatic = focus_at(&trial.frame, cursor, &mut trial.ledger)?
        .filter(|focus| trial.frame.selections.fields[focus.field].operands[0] & 8 != 0);
    for index in 0..trial.frame.selections.fields.len() {
        trial.ledger.screen.charge(R::Work, 1)?;
        let field = &mut trial.frame.selections.fields[index];
        if field.live {
            trial.ledger.screen.charge(R::Work, field.choices.len())?;
            for choice in field.choices.iter_mut().flatten() {
                choice.selected = false;
            }
            redraw(&mut trial.frame, index, ccsid, &mut trial.ledger)?;
        }
    }
    if let Some(focus) = automatic {
        // The AID prefix uses the cursor at the key, before Erase Input returns to Home.
        trial.frame.controls.cursor = cursor;
        Ok(action_aid(keys(trial, focus, ccsid)?))
    } else {
        Ok(ACCEPTED)
    }
}

pub(super) fn dispatch(
    trial: &mut Transaction,
    action: A,
    config: DisplayConfig,
) -> Result<Option<Outcome>, DisplayError> {
    if trial.aux.sysreq.is_some() {
        return Ok(matches!(
            action,
            A::Choose { .. }
                | A::SelectionScroll { .. }
                | A::ScrollbarClick { .. }
                | A::ScrollbarDrag { .. }
        )
        .then_some(ACCEPTED));
    }
    let cursor = trial.frame.controls.cursor;
    let ccsid = config.ccsid;
    let focus = match action {
        A::Choose {
            field,
            choice,
            action,
        } => {
            let (field, owner) = visible_field(&trial.frame, field).ok_or_else(invalid)?;
            trial.ledger.screen.charge(
                R::Work,
                trial.frame.selections.fields.len() + owner.choices.len(),
            )?;
            let (choice, slot) = visible_choice(owner, choice).ok_or_else(invalid)?;
            let slot = *slot;
            let move_cursor = owner.operands[1] & 2 == 0;
            let focus = SelectionFocus { field, choice };
            if !enabled(slot) {
                return Ok(Some(Outcome::Operator {
                    code: 132,
                    cursor: None,
                }));
            }
            if move_cursor {
                let moved = navigation::selection_move(
                    &mut trial.frame,
                    K::Tab,
                    slot.text_start,
                    &mut trial.ledger,
                )?;
                if !matches!(moved, Outcome::Accepted { .. }) {
                    return Ok(Some(moved));
                }
            }
            let outcome = alter(
                trial,
                focus,
                action != ChoiceAction::Deselect,
                action == ChoiceAction::Deselect,
                ccsid,
            )?;
            return if action == ChoiceAction::Activate {
                Ok(Some(action_aid(keys(trial, focus, ccsid)?)))
            } else {
                Ok(Some(outcome))
            };
        }
        A::SelectionScroll { field, row } => return spin(trial, field, row).map(Some),
        A::ScrollbarClick { bar, offset } => return click_bar(trial, bar, offset).map(Some),
        A::ScrollbarDrag { target, to, .. } => return drag_bar(trial, target, to, ccsid).map(Some),
        A::Key(K::Left | K::Right | K::Up | K::Down | K::Tab | K::BackTab | K::Delete)
        | A::Character(_)
        | A::Aid(AidKey::Enter) => focus_at(&trial.frame, cursor, &mut trial.ledger)?,
        _ => None,
    };
    let Some(mut focus) = focus else {
        return Ok(None);
    };
    let owner = &trial.frame.selections.fields[focus.field];
    let flags = owner.operands[0];
    let slot = choice_at(&trial.frame, focus)?;
    match action {
        A::Key(key @ (K::Left | K::Right | K::Up | K::Down | K::Tab | K::BackTab)) => {
            step(trial, focus, key, config)
        }
        A::Aid(AidKey::Enter) => {
            if flags & 2 != 0 {
                let result = alter(trial, focus, true, false, ccsid)?;
                if !matches!(result, Outcome::Accepted { .. }) {
                    return Ok(Some(result));
                }
            }
            let outcome = if choice_at(&trial.frame, focus)?.selected {
                action_aid(keys(trial, focus, ccsid)?)
            } else {
                Outcome::Aid(AidKey::Enter)
            };
            Ok(Some(outcome))
        }
        A::Character(ch) => {
            let expected = text::byte_text(ccsid, owner.operands[14])?;
            let mut selected = ch != ' ' || !slot.selected;
            let preserve = ch == ' ' && owner.kind == SelectionKind::PushButtons;
            if ch != '/' && ch != ' ' && !ch.to_uppercase().eq(expected.to_uppercase()) {
                let Some((choice, _)) = command_keys(
                    owner,
                    None,
                    Some(ch),
                    trial.frame.geometry,
                    ccsid,
                    &mut trial.ledger,
                )?
                else {
                    return Ok(Some(Outcome::Operator {
                        code: 131,
                        cursor: None,
                    }));
                };
                focus.choice = choice;
                let target = choice_at(&trial.frame, focus)?.text_start;
                let moved = navigation::selection_move(
                    &mut trial.frame,
                    K::Tab,
                    target,
                    &mut trial.ledger,
                )?;
                if !matches!(moved, Outcome::Accepted { .. }) {
                    return Ok(Some(moved));
                }
                selected = true;
            }
            let result = alter(trial, focus, selected, preserve, ccsid)?;
            if matches!(result, Outcome::Accepted { .. }) && flags & 0x0c != 0 {
                Ok(Some(action_aid(keys(trial, focus, ccsid)?)))
            } else {
                Ok(Some(result))
            }
        }
        A::Key(K::Delete) => {
            let result = alter(trial, focus, false, true, ccsid)?;
            if matches!(result, Outcome::Accepted { .. }) && flags & 8 != 0 {
                Ok(Some(action_aid(keys(trial, focus, ccsid)?)))
            } else {
                Ok(Some(result))
            }
        }
        _ => Ok(None),
    }
}
