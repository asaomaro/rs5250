//! Public input has one candidate, ledger and publication boundary (native-display-input D42/D43).
//! Domain refusal may retain an earlier accepted edit; every resource, codec infrastructure or projection error drops the whole candidate.
use std::time::Instant;

use super::super::{
    DisplayState,
    apply::{Applied, Progress},
    control,
    effects::{Effect, PendingAidId},
    error::{DisplayError, DisplayResource},
    transaction::Transaction,
};
use super::{
    InputAction as A, InputApplied, InputBlock, InputKey as K, InputOutcome, InputRejection,
    PointerButton, PointerPhase, aid, edit, gui, mouse, navigation,
};
use crate::{
    aid_keys::AidKey,
    screen::{error::ScreenResource, field::DbcsType},
};

/// Gate predicates enumerate actual editing operations rather than treating every key as a character.
fn editing(action: A) -> bool {
    matches!(
        action,
        A::Character(_)
            | A::Choose { .. }
            | A::SelectionScroll { .. }
            | A::ScrollbarClick { .. }
            | A::ScrollbarDrag { .. }
            | A::Key(
                K::Backspace
                    | K::Delete
                    | K::EraseEof
                    | K::EraseField
                    | K::EraseInput
                    | K::FieldExit
                    | K::FieldPlus
                    | K::FieldMinus
                    | K::Dup
                    | K::FieldMark
            )
    )
}
/// Only arrow keys can release operator help before dispatch.
fn arrow(action: A) -> bool {
    matches!(action, A::Key(K::Left | K::Right | K::Up | K::Down))
}
/// A message-less operator notification has flags to release but no saved row to acknowledge.
fn clear_error(
    trial: &mut Transaction,
    limits: &super::super::limits::DisplayLimits,
) -> Result<(), DisplayError> {
    if trial.aux.message.is_some() {
        control::acknowledge(
            &mut trial.frame,
            &mut trial.aux.message,
            limits,
            &mut trial.ledger,
            &mut trial.effects,
        )?;
    } else {
        trial.frame.controls.error_mode = false;
        trial.frame.controls.error_help = false;
    }
    Ok(())
}
/// All private T7 movement/control implementations are reachable through a closed mapping.
fn navigation_key(key: K) -> Option<navigation::Key> {
    use navigation::Key as N;
    Some(match key {
        K::Left => N::Left,
        K::Right => N::Right,
        K::Up => N::Up,
        K::Down => N::Down,
        K::Tab => N::Tab,
        K::BackTab => N::BackTab,
        K::Home => N::Home,
        K::End => N::End,
        K::Newline => N::Newline,
        K::FieldExit => N::FieldExit,
        K::FieldPlus => N::FieldPlus,
        K::FieldMinus => N::FieldMinus,
        K::Dup => N::Dup,
        K::FieldMark => N::FieldMark,
        _ => return None,
    })
}
/// Cursor-input selection borrows dynamic field extents and charges every table visit to the same call.
fn row_candidate(
    trial: &mut Transaction,
    row: usize,
    low: usize,
    high: usize,
    reverse: bool,
) -> Result<Option<usize>, DisplayError> {
    let cols = trial.frame.geometry.cols();
    let row_start = row * cols;
    for step in 0..trial.frame.fields.len() {
        trial.ledger.screen.charge(ScreenResource::Work, 1)?;
        let id = if reverse {
            trial.frame.fields.len() - 1 - step
        } else {
            step
        };
        let field = &trial.frame.fields[id];
        if field.spec.ffw.bypass() {
            continue;
        }
        let len =
            super::super::field::effective_input_len(&trial.frame, &field.spec, &mut trial.ledger)?;
        let begin = field.spec.start.max(row_start + low);
        let end = (field.spec.start + len).min(row_start + high + 1);
        if begin < end {
            return Ok(Some(if reverse { end - 1 } else { begin }));
        }
    }
    Ok(None)
}
/// FFT cursor-input footer runs only for actually processed operations; ordinary caret movement can deliberately retain a hint.
fn footer(trial: &mut Transaction, action: A, processed: bool) -> Result<(), DisplayError> {
    if !processed || !trial.frame.controls.cursor_move_input {
        return Ok(());
    }
    trial.frame.controls.vertical_hint = None;
    if !arrow(action) {
        return Ok(());
    }
    let cursor = trial.frame.controls.cursor;
    if edit::field_at(&trial.frame, cursor, &mut trial.ledger)?
        .is_some_and(|(id, _)| !trial.frame.fields[id].spec.ffw.bypass())
    {
        return Ok(());
    }
    let rows = trial.frame.geometry.rows();
    let cols = trial.frame.geometry.cols();
    let row = cursor / cols;
    let col = cursor % cols;
    let mut selected = None;
    match action {
        A::Key(K::Left | K::Right) => {
            let left = matches!(action, A::Key(K::Left));
            for step in 0..=rows {
                let r = if left {
                    (row + rows - step % rows) % rows
                } else {
                    (row + step) % rows
                };
                let low = if step == 0 && !left { col } else { 0 };
                let high = if step == 0 && left { col } else { cols - 1 };
                selected = row_candidate(trial, r, low, high, left)?;
                if selected.is_some() {
                    break;
                }
            }
        }
        _ => {
            let up = matches!(action, A::Key(K::Up));
            for step in 0..rows {
                let r = if up {
                    (row + rows - step) % rows
                } else {
                    (row + step) % rows
                };
                let left = row_candidate(trial, r, 0, col, true)?;
                let right = row_candidate(trial, r, col, cols - 1, false)?;
                // FFT retains the first flat target as its signed comparison origin even after scanning a different row (F98).
                selected = match (left, right) {
                    (Some(l), Some(r)) => Some(
                        if (cursor as i128 - l as i128) < (r as i128 - cursor as i128) {
                            l
                        } else {
                            r
                        },
                    ),
                    (l, r) => l.or(r),
                };
                if selected.is_some() {
                    break;
                }
            }
        }
    }
    let mut target = selected.unwrap_or(0);
    if let Some((id, _)) = edit::field_at(&trial.frame, target, &mut trial.ledger)?
        && trial.frame.cells[target].host == 14
        && trial.frame.fields[id].spec.dbcs != DbcsType::Open
    {
        target += 1;
    }
    if trial
        .frame
        .cells
        .get(target)
        .is_some_and(|cell| cell.dbcs == super::super::frame::DbcsRole::Trail)
    {
        target = target.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
    }
    if target >= trial.frame.cells.len() {
        return Err(DisplayError::InvalidAddress { offset: 0 });
    }
    trial.frame.controls.cursor = target;
    Ok(())
}

impl DisplayState {
    /// Apply one native action atomically; even ignored actions publish a bounded, privacy-masked snapshot.
    pub fn input(&mut self, action: A) -> Result<InputApplied, DisplayError> {
        self.input_at(action, Instant::now())
    }

    pub(crate) fn input_at(
        &mut self,
        action: A,
        now: Instant,
    ) -> Result<InputApplied, DisplayError> {
        let continuing = self
            .pending
            .as_ref()
            .is_some_and(|p| p.reason == super::super::apply::WaitReason::Sysreq);
        if self.pending.is_some() && !continuing {
            return Err(DisplayError::Busy);
        }
        let input_bytes = match action {
            A::Character(ch) => ch.len_utf8(),
            _ => 0,
        };
        self.limits
            .check(DisplayResource::InputBytes, input_bytes)?;
        self.limits.check(DisplayResource::Commands, 1)?;
        if let A::MoveTo { row, column } | A::Pointer { row, column, .. } = action {
            self.frame.geometry.position(row, column)?;
        }
        gui::validate(&self.frame, action)?;
        // Rejected call shape never started a trial and must not turn a healthy wait fatal (native-display-input D46).
        let sequence = self
            .input_sequence
            .checked_add(1)
            .and_then(std::num::NonZeroU64::new)
            .ok_or(DisplayError::ReplyCapacity)?;
        let input_id = super::super::effects::PendingAidId(sequence);
        let result = self.input_inner(action, continuing, input_bytes, input_id, now);
        if result.is_ok() {
            self.input_sequence = sequence.get();
        }
        if continuing {
            result.map_err(DisplayError::fatal_continuation)
        } else {
            result
        }
    }
    /// Only this inner candidate mutates input state; the outer capability gate preserves ordinary message Busy.
    fn input_inner(
        &mut self,
        action: A,
        continuing: bool,
        input_bytes: usize,
        input_id: PendingAidId,
        now: Instant,
    ) -> Result<InputApplied, DisplayError> {
        let mut trial = self.input_transaction(input_bytes)?;
        trial
            .ledger
            .reserve(size_of::<InputApplied>() - size_of::<Applied>())?;
        let before_cursor = trial.frame.controls.cursor;
        let had_sysreq = trial.aux.sysreq.is_some();
        let locked = trial.frame.controls.keyboard_locked;
        let pointer_press = matches!(
            action,
            A::Pointer {
                phase: PointerPhase::Press,
                ..
            }
        );
        let pointer_error = trial.frame.controls.error_mode
            && matches!(action, A::Pointer { .. })
            && !pointer_press;
        let pointer_ack = pointer_error
            && matches!(action,
            A::Pointer { row, button: PointerButton::Left, phase: PointerPhase::Click, .. }
                if row + 1 == trial.frame.controls.message_row);
        let allowed = matches!(
            action,
            A::Key(K::ToggleInsert) | A::Aid(AidKey::SysReq | AidKey::Attn)
        ) || matches!(action, A::Key(K::Reset)) && trial.frame.controls.error_mode;
        let outcome = if locked && !allowed {
            if mouse::queue_while_locked(&mut trial, action, input_id)? {
                InputOutcome::Accepted
            } else {
                InputOutcome::Ignored(InputBlock::Locked)
            }
        } else if trial.frame.controls.error_help
            && !matches!(action, A::Key(K::Reset))
            && !arrow(action)
        {
            InputOutcome::Ignored(InputBlock::AwaitingHelp)
        } else if pointer_error && !pointer_ack {
            InputOutcome::Ignored(InputBlock::HostError)
        } else {
            if trial.frame.controls.error_help {
                clear_error(&mut trial, &self.limits)?;
            }
            if trial.frame.controls.error_mode && editing(action) {
                trial
                    .effects
                    .push(Effect::Alarm, &self.limits, &mut trial.ledger)?;
                InputOutcome::Ignored(InputBlock::HostError)
            } else {
                let error_help =
                    trial.frame.controls.error_mode && matches!(action, A::Aid(AidKey::Help));
                if trial.frame.controls.error_mode && !pointer_press {
                    clear_error(&mut trial, &self.limits)?;
                }
                // Editing requires the translated current owner, not a second value cache or masked snapshot.
                super::super::text::translate(
                    &mut trial.frame,
                    self.config.ccsid,
                    &mut trial.ledger,
                )?;
                super::super::write::finalize(&mut trial.frame, &mut trial.ledger)?;
                let cursor = trial.frame.controls.cursor;
                let suppressed = matches!(action, A::Key(K::Left))
                    && trial.frame.controls.field_exited
                    && edit::field_at(&trial.frame, cursor, &mut trial.ledger)?.is_some();
                trial
                    .ledger
                    .screen
                    .charge(ScreenResource::Work, trial.frame.fields.len())?;
                let no_end = matches!(action, A::Key(K::End))
                    && trial.frame.fields.iter().all(|f| f.spec.ffw.bypass());
                let mut pointer_caret = None;
                let (raw, mut processed) = if pointer_ack {
                    (edit::Outcome::Accepted { completion: None }, false)
                } else if error_help {
                    trial.frame.controls.error_help = true;
                    let body = trial.frame.controls.error_text.packed();
                    aid::header(&mut trial, 1, &body, &self.limits)?;
                    trial.effects.mark_input_aid();
                    (edit::Outcome::Accepted { completion: None }, false)
                } else if let Some(outcome) = gui::dispatch(&mut trial, action, self.config)? {
                    (outcome, true)
                } else {
                    match action {
                        A::Character(ch) => (
                            navigation::character(
                                &mut trial.frame,
                                ch,
                                self.config.ccsid,
                                &self.limits,
                                &mut trial.ledger,
                            )?,
                            true,
                        ),
                        A::Aid(key) => {
                            aid::send(&mut trial, key, input_id, self.config, &self.limits)?
                        }
                        A::MoveTo { row, column } => (
                            navigation::key(
                                &mut trial.frame,
                                navigation::Key::MoveTo { row, col: column },
                                self.config.ccsid,
                                &self.limits,
                                &mut trial.ledger,
                            )?,
                            true,
                        ),
                        A::Pointer { .. } => {
                            let (outcome, processed, caret) = mouse::dispatch(
                                &mut trial,
                                action,
                                mouse::EventClock {
                                    now,
                                    interval: self.pointer_interval,
                                    origin: input_id,
                                },
                                self.config,
                                &self.limits,
                            )?;
                            pointer_caret = caret;
                            if pointer_press
                                && trial.frame.controls.error_mode
                                && matches!(outcome, edit::Outcome::HostAid(_))
                            {
                                clear_error(&mut trial, &self.limits)?;
                            }
                            (outcome, processed)
                        }
                        A::Choose { .. }
                        | A::SelectionScroll { .. }
                        | A::ScrollbarClick { .. }
                        | A::ScrollbarDrag { .. } => {
                            return Err(DisplayError::InvalidFrame);
                        }
                        A::Key(K::ToggleInsert) => {
                            trial.frame.controls.insert_mode = !trial.frame.controls.insert_mode;
                            (edit::Outcome::Accepted { completion: None }, false)
                        }
                        A::Key(K::Reset) => {
                            trial.frame.controls.insert_mode = false;
                            trial.frame.controls.keyboard_locked = false;
                            clear_error(&mut trial, &self.limits)?;
                            super::sysreq::restore(
                                &mut trial.frame,
                                &mut trial.aux,
                                false,
                                false,
                                &self.limits,
                                &mut trial.ledger,
                                self.config.ccsid,
                            )?;
                            if let Some(locked) = trial.frame.controls.error_during_sysreq.take() {
                                trial.frame.controls.keyboard_locked = locked;
                            }
                            (edit::Outcome::Accepted { completion: None }, true)
                        }
                        A::Key(K::Delete | K::Backspace) => {
                            let outcome = edit::delete(
                                &mut trial.frame,
                                matches!(action, A::Key(K::Backspace)),
                                &self.limits,
                                &mut trial.ledger,
                            )?;
                            let processed = matches!(outcome, edit::Outcome::Accepted { .. });
                            if processed {
                                let edited = trial.frame.controls.cursor;
                                edit::wrap::after_edit(
                                    &mut trial.frame,
                                    edited,
                                    self.config.ccsid,
                                    &mut trial.ledger,
                                )?;
                            }
                            (outcome, processed)
                        }
                        A::Key(K::EraseEof | K::EraseField | K::EraseInput) => {
                            let kind = match action {
                                A::Key(K::EraseEof) => edit::Erase::Eof,
                                A::Key(K::EraseField) => edit::Erase::Field,
                                _ => edit::Erase::Input,
                            };
                            let outcome = edit::erase(
                                &mut trial.frame,
                                kind,
                                &self.limits,
                                &mut trial.ledger,
                            )?;
                            let outcome = if kind == edit::Erase::Input
                                && matches!(outcome, edit::Outcome::Accepted { .. })
                            {
                                let outcome =
                                    gui::erase_input(&mut trial, cursor, self.config.ccsid)?;
                                // The ACS Erase Input caret skips Home's SO in a DBCS session (F14).
                                let home = trial.frame.controls.home;
                                if matches!(outcome, edit::Outcome::Accepted { .. })
                                    && crate::terminal_type::is_dbcs_ccsid(self.config.ccsid)
                                    && home + 1 < trial.frame.cells.len()
                                    && trial.frame.cells[home].host == 14
                                {
                                    trial.frame.controls.cursor = home + 1;
                                }
                                outcome
                            } else {
                                outcome
                            };
                            // EraseField/Input are processed even on refusal; EOF, like Delete, requires actual success.
                            let processed = !matches!(action, A::Key(K::EraseEof))
                                || matches!(outcome, edit::Outcome::Accepted { .. });
                            (outcome, processed)
                        }
                        A::Key(
                            key @ (K::FieldExit
                            | K::FieldPlus
                            | K::FieldMinus
                            | K::Dup
                            | K::FieldMark),
                        ) => navigation::completion_key(
                            &mut trial.frame,
                            navigation_key(key).ok_or(DisplayError::InvalidFrame)?,
                            self.config.ccsid,
                            &self.limits,
                            &mut trial.ledger,
                        )?,
                        A::Key(key) => (
                            navigation::key(
                                &mut trial.frame,
                                navigation_key(key).ok_or(DisplayError::InvalidFrame)?,
                                self.config.ccsid,
                                &self.limits,
                                &mut trial.ledger,
                            )?,
                            !suppressed && !no_end,
                        ),
                    }
                };
                // A completed character/control remains processed when its later AID validation refuses; ordinary departure refusals do not.
                let aid_handoff = matches!(raw, edit::Outcome::Aid(_) | edit::Outcome::HostAid(_));
                let delivered = match raw {
                    edit::Outcome::Aid(key) => Some(aid::send(
                        &mut trial,
                        key,
                        input_id,
                        self.config,
                        &self.limits,
                    )?),
                    edit::Outcome::HostAid(aid) => Some(aid::send_code(
                        &mut trial,
                        aid,
                        aid::Origin::Input(input_id),
                        self.config,
                        &self.limits,
                    )?),
                    _ => None,
                };
                let mut aid_cursor_processed = false;
                let raw = if let Some((result, aid_processed)) = delivered {
                    aid_cursor_processed = aid_processed;
                    if matches!(action, A::Key(K::Home)) {
                        processed = aid_processed;
                    } else {
                        processed |= aid_processed;
                    }
                    result
                } else {
                    raw
                };
                if matches!(
                    raw,
                    edit::Outcome::Operator { .. }
                        | edit::Outcome::Encoding
                        | edit::Outcome::ReturnCapacity
                ) && !aid_handoff
                    && !aid_cursor_processed
                    && (matches!(action, A::Character(_))
                        || arrow(action)
                        || matches!(action, A::MoveTo { .. }))
                {
                    processed = false;
                }
                let outcome = match raw {
                    edit::Outcome::Accepted { .. } => InputOutcome::Accepted,
                    edit::Outcome::Operator { code, cursor } => {
                        if let Some(cursor) = cursor {
                            trial.frame.controls.cursor = cursor;
                        }
                        aid::operator(&mut trial, code, self.config.ccsid, &self.limits)?;
                        InputOutcome::Rejected(InputRejection::Operator(code))
                    }
                    edit::Outcome::Encoding | edit::Outcome::ReturnCapacity => {
                        trial
                            .effects
                            .push(Effect::Alarm, &self.limits, &mut trial.ledger)?;
                        InputOutcome::Rejected(if matches!(raw, edit::Outcome::Encoding) {
                            InputRejection::Encoding
                        } else {
                            InputRejection::ReturnCapacity
                        })
                    }
                    edit::Outcome::Aid(_) | edit::Outcome::HostAid(_) => {
                        return Err(DisplayError::InvalidFrame);
                    }
                };
                if aid_handoff && matches!(action, A::Key(K::EraseInput)) {
                    trial.frame.controls.cursor = trial.frame.controls.home;
                }
                if !matches!(action, A::Character(_)) {
                    trial.frame.controls.field_exited = false;
                }
                if matches!(outcome, InputOutcome::Accepted)
                    && let Some(caret) = pointer_caret
                {
                    trial.frame.controls.cursor = caret;
                }
                footer(&mut trial, action, processed)?;
                if matches!(outcome, InputOutcome::Accepted) {
                    gui::refresh_focus(&mut trial, self.config.ccsid)?;
                }
                outcome
            }
        };
        if locked && !trial.frame.controls.keyboard_locked {
            mouse::release_locked_aid(&mut trial, self.config, &self.limits)?;
        }
        if trial.frame.controls.cursor != before_cursor
            && (!had_sysreq || trial.aux.sysreq.is_some())
        {
            super::super::highlight::settle_cursor(&mut trial.frame, &mut trial.ledger)?;
        }
        if continuing {
            trial.frame.controls.cleared = false;
            trial.frame.controls.restored = false;
            let applied = self.finish_sysreq_input(trial)?;
            return Ok(InputApplied {
                queued_aid: applied.aid.pending.filter(|&id| id == input_id),
                applied,
                outcome,
            });
        }
        let applied = self.commit_input(trial)?;
        Ok(InputApplied {
            queued_aid: applied.aid.pending.filter(|&id| id == input_id),
            applied,
            outcome,
        })
    }

    pub(super) fn commit_input(&mut self, mut trial: Transaction) -> Result<Applied, DisplayError> {
        trial.frame.controls.cleared = false;
        trial.frame.controls.restored = false;
        let screen = trial.project(&self.limits)?;
        let status = trial.status();
        let aid = trial.effects.aid(trial.frame.controls.pending_aid_id);
        let effects = trial.effects.into_boxed();
        self.frame = trial.frame;
        self.aux = trial.aux;
        Ok(Applied {
            screen,
            effects,
            progress: Progress::Complete,
            status,
            aid,
        })
    }

    /// Supply the platform double-click interval. An unavailable or invalid millisecond value uses 500 ms.
    pub fn set_pointer_click_interval(&mut self, interval: std::time::Duration) {
        self.pointer_interval = if interval.is_zero() || interval.as_millis() > u128::from(u32::MAX)
        {
            super::super::mouse::DOUBLE_CLICK_INTERVAL
        } else {
            interval
        };
    }

    #[cfg(feature = "client")]
    pub(crate) fn cancel_pointer_transaction(&mut self) {
        self.frame.mouse.delayed = None;
        self.frame.mouse.pair = None;
        self.frame.mouse.locked_aid = None;
        // The conversation handles active delivery receipts before ending the record mode.
        // A locally owned AID can still have come from a pointer timer or from a lock release.
        if self.frame.controls.pending_aid_id.is_some() {
            self.frame.controls.set_pending_aid(0, None);
        }
    }

    /// The deadline belongs to one accepted gesture. A message or an earlier AID may temporarily own the interactive format.
    pub fn next_pointer_deadline(&self) -> Option<(Instant, PendingAidId)> {
        if self.pending.is_some()
            || self.aux.sysreq.is_some()
            || self.frame.controls.pending_aid != 0
        {
            return None;
        }
        self.frame.mouse.delayed.map(|work| (work.due, work.origin))
    }

    /// Settle one still-current timer, through the same publication as ordinary local input.
    pub fn expire_pointer(
        &mut self,
        now: Instant,
        origin: PendingAidId,
    ) -> Result<Option<Applied>, DisplayError> {
        if !self
            .next_pointer_deadline()
            .is_some_and(|(due, id)| id == origin && due <= now)
        {
            return Ok(None);
        }
        let mut trial = self.input_transaction(0)?;
        let work = trial
            .frame
            .mouse
            .delayed
            .take()
            .ok_or(DisplayError::InvalidFrame)?;
        if work.erase_marker
            && trial.frame.mouse.marker == work.first
            && trial
                .frame
                .mouse
                .pair
                .is_none_or(|pair| !pair.definition.marker())
        {
            trial.frame.mouse.marker = None;
        }
        trial.frame.controls.cursor = work.cursor;
        clear_error(&mut trial, &self.limits)?;
        mouse::send_retained(
            &mut trial,
            super::super::reply::ReplyAid::Pointer {
                code: work.code,
                first: work.first,
            },
            origin,
            self.config,
            &self.limits,
        )?;
        gui::refresh_focus(&mut trial, self.config.ccsid)?;
        super::super::highlight::settle_cursor(&mut trial.frame, &mut trial.ledger)?;
        self.commit_input(trial).map(Some)
    }
}
