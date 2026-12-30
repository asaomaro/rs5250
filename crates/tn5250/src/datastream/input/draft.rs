//! Vue owns an unsubmitted draft; this owner validates its semantic edits in one native candidate.
//! Character replay is deliberately avoided: field completion must not emit an intermediate auto-AID.
use super::{
    InputApplied, InputBlock, InputOutcome, InputRejection, aid, character, edit, validation,
};
use crate::{
    aid_keys::AidKey,
    datastream::{
        DisplayState,
        effects::{Effect, PendingAidId},
        error::{DisplayError, DisplayResource as R, UnsupportedFeature},
        frame::{DbcsRole, Frame},
        limits::Ledger,
        transaction::Transaction,
    },
    screen::{error::ScreenResource, field::DbcsType, model::Columns},
};
use std::fmt;

/// A session consumer must pair this request with the publication's DisplayVersion.
#[derive(Clone, PartialEq, Eq)]
pub struct Draft {
    pub fields: Vec<FieldDraft>,
    pub cursor: usize,
    pub aid: AidKey,
}

impl fmt::Debug for Draft {
    /// Even rejected drafts can contain passwords; only counts belong in diagnostics.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Draft")
            .field("fields", &self.fields.len())
            .finish_non_exhaustive()
    }
}

/// Declaration identity and sorted, non-overlapping physical edits belong to one base publication.
#[derive(Clone, PartialEq, Eq)]
pub struct FieldDraft {
    pub start: usize,
    pub length: usize,
    pub edits: Vec<DraftEdit>,
    pub completion: Option<Completion>,
    pub either_active: Option<bool>,
}
impl fmt::Debug for FieldDraft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FieldDraft")
            .field("edits", &self.edits.len())
            .finish_non_exhaustive()
    }
}

/// Completion carries the actual key and pre-completion caret, never a client assertion of validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Completion {
    pub offset: usize,
    pub key: CompletionKey,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKey {
    Exit,
    Plus,
    Minus,
}

/// Offsets address cells in this same field; omitted cells keep their original private contents.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DraftEdit {
    pub offset: usize,
    pub value: DraftValue,
}
impl fmt::Debug for DraftEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DraftEdit { .. }")
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DraftValue {
    Character(char),
    Null,
    /// Resolve only within this field in the unchanged base frame, including masked contents.
    Retain {
        source: usize,
        length: usize,
    },
    Dup,
    FieldMark,
    ShiftOut,
    ShiftIn,
}
impl fmt::Debug for DraftValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DraftValue(<redacted>)")
    }
}

/// Complex NLS (DBCS/Unicode/continued) is validated per cell; embedded display attributes are allowed
/// unless they belong to another field's SF start boundary.
fn editable_cells(frame: &Frame, id: usize, ledger: &mut Ledger) -> Result<(), DisplayError> {
    let field = frame.fields[id];
    let end = field
        .spec
        .start
        .checked_add(field.spec.len)
        .ok_or(DisplayError::InvalidFrame)?;
    let cells = frame
        .cells
        .get(field.spec.start..end)
        .ok_or(DisplayError::InvalidFrame)?;
    ledger.screen.charge(ScreenResource::Work, cells.len())?;
    let is_pure = field.spec.dbcs == DbcsType::Pure;
    let last_idx = cells.len().saturating_sub(1);
    if cells.iter().enumerate().any(|(idx, c)| {
        let disallowed_nls = c.nls.is_some()
            && !(is_pure
                && ((idx == 0 && c.nls == Some(super::super::frame::NlsMarker::Begin))
                    || (idx == last_idx && c.nls == Some(super::super::frame::NlsMarker::End))));
        disallowed_nls || c.scrollbar.is_some() || (c.field_attribute && c.marker.is_none())
    }) {
        return Err(DisplayError::UnsupportedFeature(
            UnsupportedFeature::FieldControl,
        ));
    }
    ledger
        .screen
        .charge(ScreenResource::Work, frame.fields.len())?;
    for (other_id, other) in frame.fields.iter().enumerate() {
        if other_id == id {
            continue;
        }
        // Reject if another field starts inside this field (`pos == other.spec.start`) or its
        // leading SF attribute byte (`other.spec.start - 1`) sits inside this field (`pos + 1 == other.spec.start`).
        let other_start = other.spec.start;
        if other_start >= field.spec.start && other_start <= end {
            return Err(DisplayError::UnsupportedFeature(
                UnsupportedFeature::FieldControl,
            ));
        }
    }
    Ok(())
}

/// Declaration identity is resolved independently of overlapping containing-field lookup.
fn field_id(frame: &Frame, field: &FieldDraft, ledger: &mut Ledger) -> Result<usize, DisplayError> {
    for (id, original) in frame.fields.iter().enumerate() {
        ledger.screen.charge(ScreenResource::Work, 1)?;
        if original.spec.start == field.start && original.spec.len == field.length {
            return Ok(id);
        }
    }
    Err(DisplayError::InvalidField { offset: 0 })
}

impl DisplayState {
    /// Validate all drafts before the single AID decision; structural/resource failures commit nothing.
    pub fn commit_draft(&mut self, draft: &Draft) -> Result<InputApplied, DisplayError> {
        // SysReq and saved message continuations retain their existing specialized input owner.
        if self.pending.is_some() || self.aux.sysreq.is_some() {
            return Err(DisplayError::Busy);
        }
        if draft.cursor >= self.frame.cells.len() {
            return Err(DisplayError::InvalidAddress { offset: 0 });
        }
        let flag = matches!(draft.aid, AidKey::Attn | AidKey::SysReq);
        if self.frame.controls.keyboard_locked && flag && !draft.fields.is_empty() {
            return Err(DisplayError::InvalidField { offset: 0 });
        }
        // InputBytes measures logical operands; host-independent Vec/enum layout is not wire input.
        let mut cost = 1 + size_of::<usize>();
        self.limits.check(R::FieldControls, draft.fields.len())?;
        for field in &draft.fields {
            cost = self
                .limits
                .checked_add(R::InputBytes, cost, 3 * size_of::<usize>() + 1)?;
            self.limits.check(R::Commands, field.edits.len())?;
            for edit in &field.edits {
                let payload = match edit.value {
                    DraftValue::Character(ch) => ch.len_utf8(),
                    DraftValue::Retain { .. } => 2 * size_of::<usize>(),
                    _ => 1,
                };
                cost =
                    self.limits
                        .checked_add(R::InputBytes, cost, size_of::<usize>() + payload)?;
            }
        }
        self.limits.check(R::InputBytes, cost)?;
        let sequence = self
            .input_sequence
            .checked_add(1)
            .and_then(std::num::NonZeroU64::new)
            .ok_or(DisplayError::ReplyCapacity)?;
        let input_id = PendingAidId(sequence);
        let mut trial = self.input_transaction(cost)?;
        let initial_cursor = trial.frame.controls.cursor;
        trial
            .ledger
            .reserve(size_of::<InputApplied>() - size_of::<super::super::apply::Applied>())?;
        let outcome = if trial.frame.controls.keyboard_locked && !flag {
            InputOutcome::Ignored(InputBlock::Locked)
        } else if trial.frame.controls.error_help {
            InputOutcome::Ignored(InputBlock::AwaitingHelp)
        } else if trial.frame.controls.error_mode {
            trial
                .effects
                .push(Effect::Alarm, &self.limits, &mut trial.ledger)?;
            InputOutcome::Ignored(InputBlock::HostError)
        } else {
            super::super::text::translate(&mut trial.frame, self.config.ccsid, &mut trial.ledger)?;
            super::super::write::finalize(&mut trial.frame, &mut trial.ledger)?;
            self.apply_draft(&mut trial, draft)?;
            let mut outcome = InputOutcome::Accepted;
            for field in &draft.fields {
                let Some(completion) = field.completion else {
                    continue;
                };
                let id = field_id(&trial.frame, field, &mut trial.ledger)?;
                let spec = trial.frame.fields[id].spec;
                let len = super::super::field::effective_input_len(
                    &trial.frame,
                    &spec,
                    &mut trial.ledger,
                )?;
                let virtual_end = completion.offset == len;
                trial.frame.controls.cursor = if virtual_end {
                    let mut end_pos = field
                        .start
                        .checked_add(len.checked_sub(1).ok_or(DisplayError::InvalidFrame)?)
                        .ok_or(DisplayError::InvalidFrame)?;
                    // A full DBCS Only/Either field ends with SI (0x0F); step back onto the last data cell
                    // so validation::finish does not trigger operator 101 while field_exited skips erase(Eof).
                    if matches!(spec.dbcs, DbcsType::Only | DbcsType::Either)
                        && len >= 2
                        && trial.frame.cells[end_pos].host == 15
                    {
                        end_pos -= 1;
                    }
                    end_pos
                } else {
                    field
                        .start
                        .checked_add(completion.offset)
                        .ok_or(DisplayError::InvalidFrame)?
                };
                trial.frame.controls.field_exited = virtual_end;
                let raw = validation::finish(
                    &mut trial.frame,
                    match completion.key {
                        CompletionKey::Exit => validation::Finish::Exit,
                        CompletionKey::Plus => validation::Finish::Plus,
                        CompletionKey::Minus => validation::Finish::Minus,
                    },
                    self.config.ccsid,
                    &self.limits,
                    &mut trial.ledger,
                )?;
                outcome = self.draft_outcome(&mut trial, raw)?;
                if outcome != InputOutcome::Accepted {
                    break;
                }
            }
            if outcome == InputOutcome::Accepted {
                let destination = edit::field_at(&trial.frame, draft.cursor, &mut trial.ledger)?
                    .map(|(id, _)| id);
                let origin = edit::field_at(&trial.frame, initial_cursor, &mut trial.ledger)?
                    .map(|(id, _)| id);
                // ACS moveCursorWithMandFillCheck also guards a cursor-only departure. Its
                // explicit Field Exit path validates completion then chooses the next field directly.
                if let Some(id) = origin.filter(|origin| Some(*origin) != destination) {
                    let spec = trial.frame.fields[id].spec;
                    trial
                        .ledger
                        .screen
                        .charge(ScreenResource::Work, draft.fields.len())?;
                    let completed = draft.fields.iter().any(|field| {
                        field.start == spec.start
                            && field.length == spec.len
                            && field.completion.is_some()
                    });
                    if !completed
                        && let Some(code) =
                            validation::leaving(&trial.frame, id, &self.limits, &mut trial.ledger)?
                    {
                        outcome = self.draft_outcome(
                            &mut trial,
                            edit::Outcome::Operator {
                                code,
                                cursor: Some(spec.start),
                            },
                        )?;
                    }
                }
                // Reaching the final field necessarily left the other edited fields. A missing
                // completion claim cannot skip the same mandatory/modulus gate used by native movement.
                for field in &draft.fields {
                    if outcome != InputOutcome::Accepted {
                        break;
                    }
                    let id = field_id(&trial.frame, field, &mut trial.ledger)?;
                    if Some(id) != destination
                        && Some(id) != origin
                        && !field.edits.is_empty()
                        && field.completion.is_none()
                        && let Some(code) =
                            validation::leaving(&trial.frame, id, &self.limits, &mut trial.ledger)?
                    {
                        outcome = self.draft_outcome(
                            &mut trial,
                            edit::Outcome::Operator {
                                code,
                                cursor: Some(field.start),
                            },
                        )?;
                        break;
                    }
                }
            }
            if outcome == InputOutcome::Accepted {
                trial.frame.controls.cursor = draft.cursor;
                trial.frame.controls.vertical_hint = None;
                // Completion of another field cannot waive the final caret field's FE check.
                trial.frame.controls.field_exited = false;
                let (raw, _) =
                    aid::send(&mut trial, draft.aid, input_id, self.config, &self.limits)?;
                outcome = self.draft_outcome(&mut trial, raw)?;
            }
            super::super::highlight::settle_cursor(&mut trial.frame, &mut trial.ledger)?;
            outcome
        };
        let applied = self.commit_input(trial)?;
        self.input_sequence = sequence.get();
        Ok(InputApplied {
            queued_aid: applied.aid.pending.filter(|&id| id == input_id),
            applied,
            outcome,
        })
    }

    /// Both draft and single-action paths attach the native operator notification to accepted edits.
    fn draft_outcome(
        &self,
        trial: &mut Transaction,
        raw: edit::Outcome,
    ) -> Result<InputOutcome, DisplayError> {
        Ok(match raw {
            edit::Outcome::Accepted { .. } => InputOutcome::Accepted,
            edit::Outcome::Operator { code, cursor } => {
                if let Some(cursor) = cursor {
                    trial.frame.controls.cursor = cursor;
                }
                aid::operator(trial, code, self.config.ccsid, &self.limits)?;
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
            // Explicit completion is deliberately not passed to navigation/auto-enter.
            edit::Outcome::Aid(_) | edit::Outcome::HostAid(_) => {
                return Err(DisplayError::InvalidFrame);
            }
        })
    }

    /// All retain reads use the untouched base frame, so earlier edits cannot become another read's source.
    fn apply_draft(&self, trial: &mut Transaction, draft: &Draft) -> Result<(), DisplayError> {
        // Privacy is a union of physical attributes and overlapping/saved declarations.
        // Reuse the publication owner rather than approximating it from this field's FFW.
        let privacy = if draft.fields.iter().any(|f| {
            f.edits
                .iter()
                .any(|e| matches!(e.value, DraftValue::Retain { .. }))
        }) {
            Some(trial.project(&self.limits)?)
        } else {
            None
        };
        let mut previous_end = 0;
        for field in &draft.fields {
            trial.ledger.command()?;
            if field.start < previous_end || field.length == 0 {
                return Err(DisplayError::InvalidField { offset: 0 });
            }
            let id = field_id(&trial.frame, field, &mut trial.ledger)?;
            let spec = trial.frame.fields[id].spec;
            if spec.ffw.bypass() || spec.ffw.shift() == crate::screen::field::Shift::Io {
                return Err(DisplayError::InvalidField { offset: 0 });
            }
            editable_cells(&trial.frame, id, &mut trial.ledger)?;
            if let Some(active) = field.either_active {
                if spec.dbcs != DbcsType::Either {
                    return Err(DisplayError::InvalidField { offset: 0 });
                }
                trial.frame.fields[id].either_active = active;
            }
            let len =
                super::super::field::effective_input_len(&trial.frame, &spec, &mut trial.ledger)?;
            previous_end = field
                .start
                .checked_add(field.length)
                .ok_or(DisplayError::InvalidFrame)?;
            if let Some(completion) = field.completion {
                if completion.offset > len || (completion.offset == len && len == 0) {
                    return Err(DisplayError::InvalidAddress { offset: 0 });
                }
                let owner_at = if completion.offset == len {
                    field.start + len - 1
                } else {
                    field.start + completion.offset
                };
                if edit::field_at(&trial.frame, owner_at, &mut trial.ledger)?
                    .map(|(owner, _)| owner)
                    != Some(id)
                {
                    return Err(DisplayError::InvalidField { offset: 0 });
                }
            }
            let mut buffer = edit::Buffer::new(
                &trial.frame,
                field.start,
                previous_end,
                &self.limits,
                &mut trial.ledger,
            )?;
            let baseline = if field
                .edits
                .iter()
                .any(|e| matches!(e.value, DraftValue::Retain { .. }))
            {
                Some(edit::Buffer::new(
                    &trial.frame,
                    field.start,
                    previous_end,
                    &self.limits,
                    &mut trial.ledger,
                )?)
            } else {
                None
            };
            let has_dbcs_content = spec.dbcs == DbcsType::None
                && buffer.cells.iter().any(|cell| {
                    matches!(
                        cell.dbcs,
                        DbcsRole::ShiftOut
                            | DbcsRole::ShiftIn
                            | DbcsRole::Lead
                            | DbcsRole::Trail
                    )
                });
            let mut effective_spec = spec;
            if has_dbcs_content {
                effective_spec.dbcs = DbcsType::Open;
            }
            let wide_control = matches!(spec.dbcs, DbcsType::Only | DbcsType::Pure)
                || (spec.dbcs == DbcsType::Either && trial.frame.fields[id].either_active);
            let mut written = 0;
            for edit in &field.edits {
                trial.ledger.command()?;
                let at = field
                    .start
                    .checked_add(edit.offset)
                    .ok_or(DisplayError::InvalidAddress { offset: 0 })?;
                match edit.value {
                    DraftValue::Character(ch) => {
                        if ch.is_control() {
                            return Err(DisplayError::Encoding);
                        }
                        let value = character::classify(
                            ch,
                            &trial.frame.fields[id],
                            self.config.ccsid,
                            &mut trial.ledger,
                        )?;
                        let width = value.columns.count();
                        let end = edit
                            .offset
                            .checked_add(width)
                            .ok_or(DisplayError::InvalidFrame)?;
                        if width == 0 || edit.offset < written || end > len {
                            return Err(DisplayError::InvalidAddress { offset: 0 });
                        }
                        let dbcs_mismatch = match spec.dbcs {
                            DbcsType::Only | DbcsType::Pure => value.columns != Columns::Two,
                            DbcsType::Either => {
                                (trial.frame.fields[id].either_active
                                    && value.columns != Columns::Two)
                                    || (!trial.frame.fields[id].either_active
                                        && value.columns != Columns::One)
                            }
                            DbcsType::None | DbcsType::Open => false,
                        };
                        if dbcs_mismatch
                            || edit::character_gate(
                                &effective_spec,
                                at,
                                field.start + len,
                                &value,
                                &mut trial.ledger,
                            )?
                            .is_some()
                        {
                            return Err(DisplayError::Encoding);
                        }
                        written = end;
                        edit::put_prepared(
                            &mut buffer,
                            at,
                            character::encode(value, &mut trial.ledger)?,
                            &mut trial.ledger,
                        )?;
                    }
                    DraftValue::Null => {
                        let end = edit
                            .offset
                            .checked_add(1)
                            .ok_or(DisplayError::InvalidFrame)?;
                        if edit.offset < written || end > len {
                            return Err(DisplayError::InvalidAddress { offset: 0 });
                        }
                        written = end;
                        buffer.clear(at, at + 1, &mut trial.ledger)?;
                    }
                    DraftValue::ShiftOut | DraftValue::ShiftIn => {
                        let end = edit
                            .offset
                            .checked_add(1)
                            .ok_or(DisplayError::InvalidFrame)?;
                        if edit.offset < written || end > len {
                            return Err(DisplayError::InvalidAddress { offset: 0 });
                        }
                        if !crate::terminal_type::is_dbcs_ccsid(self.config.ccsid)
                            || !matches!(
                                effective_spec.dbcs,
                                DbcsType::Open | DbcsType::Either | DbcsType::Only
                            )
                        {
                            return Err(DisplayError::Encoding);
                        }
                        written = end;
                        edit::put_shift(
                            &mut buffer,
                            at,
                            matches!(edit.value, DraftValue::ShiftOut),
                            &mut trial.ledger,
                        )?;
                    }
                    DraftValue::Retain { source, length } => {
                        let end = edit
                            .offset
                            .checked_add(length)
                            .ok_or(DisplayError::InvalidFrame)?;
                        if length == 0 || edit.offset < written || end > len {
                            return Err(DisplayError::InvalidAddress { offset: 0 });
                        }
                        let source_end = source
                            .checked_add(length)
                            .ok_or(DisplayError::InvalidFrame)?;
                        if source_end > len {
                            return Err(DisplayError::InvalidAddress { offset: 0 });
                        }
                        let first_span = edit::glyph_span(
                            &trial.frame,
                            field.start + source,
                            &mut trial.ledger,
                        )?;
                        let last_span = edit::glyph_span(
                            &trial.frame,
                            field.start + source_end - 1,
                            &mut trial.ledger,
                        )?;
                        if first_span.start != field.start + source
                            || last_span.end != field.start + source_end
                        {
                            return Err(DisplayError::InvalidAddress { offset: 0 });
                        }
                        trial.ledger.screen.charge(ScreenResource::Work, length)?;
                        let privacy = privacy.as_ref().ok_or(DisplayError::InvalidFrame)?;
                        for step in 0..length {
                            trial.ledger.screen.charge(ScreenResource::Work, 1)?;
                            if privacy.is_hidden_at(field.start + source + step) != Some(false)
                                && privacy.is_hidden_at(at + step) != Some(true)
                            {
                                return Err(DisplayError::InvalidField { offset: 0 });
                            }
                        }
                        let original = baseline
                            .as_ref()
                            .ok_or(DisplayError::InvalidFrame)?
                            .cells
                            .get(source..source_end)
                            .ok_or(DisplayError::InvalidFrame)?;
                        // Retaining in place preserves host edit-mask literals and embedded display attributes.
                        // Moving them is new input and cannot relocate attribute markers.
                        if source != edit.offset {
                            for (index, cell) in original.iter().enumerate() {
                                if cell.marker.is_some() || cell.field_attribute {
                                    return Err(DisplayError::Encoding);
                                }
                                if cell.dbcs == DbcsRole::Trail {
                                    continue;
                                }
                                if matches!(cell.dbcs, DbcsRole::ShiftOut | DbcsRole::ShiftIn) {
                                    continue;
                                }
                                let ch = match cell.translated {
                                    super::super::frame::Translated::Scalar(ch) => ch,
                                    super::super::frame::Translated::WireUnit(0) => continue,
                                    _ => return Err(DisplayError::Encoding),
                                };
                                if ch.is_control() || matches!(cell.host, 28 | 30) {
                                    return Err(DisplayError::Encoding);
                                }
                                let value = character::classify(
                                    ch,
                                    &trial.frame.fields[id],
                                    self.config.ccsid,
                                    &mut trial.ledger,
                                )?;
                                if edit::character_gate(
                                    &effective_spec,
                                    at + index,
                                    field.start + len,
                                    &value,
                                    &mut trial.ledger,
                                )?
                                .is_some()
                                {
                                    return Err(DisplayError::Encoding);
                                }
                            }
                        }
                        written = end;
                        buffer.cells[edit.offset..end].copy_from_slice(original);
                    }
                    DraftValue::Dup | DraftValue::FieldMark => {
                        let width = if wide_control { 2 } else { 1 };
                        let end = edit
                            .offset
                            .checked_add(width)
                            .ok_or(DisplayError::InvalidFrame)?;
                        if edit.offset < written || end > len {
                            return Err(DisplayError::InvalidAddress { offset: 0 });
                        }
                        if !spec.ffw.dup_enabled() {
                            return Err(DisplayError::InvalidField { offset: 0 });
                        }
                        written = end;
                        validation::put_control(
                            &mut buffer,
                            at,
                            if edit.value == DraftValue::Dup {
                                validation::Control::Dup
                            } else {
                                validation::Control::FieldMark
                            },
                            wide_control,
                            spec.unicode.is_some(),
                            &mut trial.ledger,
                        )?;
                    }
                }
            }
            // Verify no edit split a 2-cell DBCS or Unicode glyph in the committed buffer.
            trial
                .ledger
                .screen
                .charge(ScreenResource::Work, buffer.cells.len())?;
            let mut idx = 0;
            while idx < buffer.cells.len() {
                let cell = buffer.cells[idx];
                if cell.dbcs == DbcsRole::Trail
                    || cell.unicode == Some(super::super::frame::UnicodeRole::Trail)
                {
                    return Err(DisplayError::InvalidAddress { offset: 0 });
                }
                let wide_dbcs = cell.dbcs == DbcsRole::Lead;
                let wide_uni = cell.unicode == Some(super::super::frame::UnicodeRole::Lead);
                if wide_dbcs || wide_uni {
                    let Some(next) = buffer.cells.get(idx + 1) else {
                        return Err(DisplayError::InvalidAddress { offset: 0 });
                    };
                    if (wide_dbcs && next.dbcs != DbcsRole::Trail)
                        || (wide_uni
                            && next.unicode != Some(super::super::frame::UnicodeRole::Trail))
                    {
                        return Err(DisplayError::InvalidAddress { offset: 0 });
                    }
                    idx += 2;
                } else {
                    idx += 1;
                }
            }
            edit::commit_unmodified(&mut trial.frame, buffer, &self.limits, &mut trial.ledger)?;
            if !field.edits.is_empty() {
                edit::modified(&mut trial.frame, id, &mut trial.ledger)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod dbcs_content_tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, DisplayState, limits::DisplayLimits},
        protocol::gds::{RecordOptions, build_record},
        screen::limits::ScreenLimits,
        terminal_type::ScreenSize,
    };

    #[test]
    fn sbcs_field_with_host_dbcs_content_accepts_shift_and_wide_draft_edits() {
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        // Clear unit, WTD (unlock keyboard) with an SBCS field (FFW 0x4000, attr 0x20, len 10)
        // prefilled with SO + DBCS 'あ' (0x44, 0x81) + SI.
        let body = [
            0x04, 0x40, // Clear Unit
            0x04, 0x11, 0x00, 0x08, // WTD (CC2 = unlock keyboard)
            0x11, 0x01, 0x02, // SBA (1, 2)
            0x1d, 0x40, 0x00, 0x20, 0x00, 0x0a, // SF len=10, SBCS (DbcsType::None)
            0x0e, 0x44, 0x81, 0x0f, // SO + DBCS + SI
        ];
        let wire = build_record(2, &body, RecordOptions::default()).unwrap();
        state.apply_record(&wire).unwrap();

        let draft = Draft {
            fields: vec![FieldDraft {
                start: 2,
                length: 10,
                either_active: None,
                edits: vec![
                    DraftEdit {
                        offset: 0,
                        value: DraftValue::ShiftOut,
                    },
                    DraftEdit {
                        offset: 1,
                        value: DraftValue::Character('あ'),
                    },
                    DraftEdit {
                        offset: 3,
                        value: DraftValue::ShiftIn,
                    },
                ],
                completion: None,
            }],
            cursor: 2,
            aid: AidKey::Enter,
        };
        let applied = state.commit_draft(&draft).unwrap();
        assert_eq!(applied.outcome, InputOutcome::Accepted);
        let pub_screen = applied.applied.screen.snapshot(&ScreenLimits::default()).unwrap();
        assert_eq!(pub_screen.cells()[2].content, crate::screen::model::PublicContent::ShiftOut);
        assert_eq!(pub_screen.cells()[5].content, crate::screen::model::PublicContent::ShiftIn);
    }

    #[test]
    fn embedded_display_attribute_retained_in_place_succeeds_and_moving_fails() {
        let build_state = || {
            let mut state = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: ScreenSize::Size24x80,
                },
                DisplayLimits::default(),
            )
            .unwrap();
            // Clear unit, WTD (unlock keyboard) with an input field (FFW 0x4000, attr 0x20, len 6)
            // containing 'A', embedded display attribute 0x22 (white/high intensity), and 'B'.
            let body = [
                0x04, 0x40, // Clear Unit
                0x04, 0x11, 0x00, 0x08, // WTD (CC2 = unlock keyboard)
                0x11, 0x01, 0x02, // SBA (1, 2) -> SF attr at 1, field data starts at 2
                0x1d, 0x40, 0x00, 0x20, 0x00, 0x06, // SF len=6
                0xc1, 0x22, 0xc2, // 'A', embedded attr 0x22, 'B'
                0x04, 0x42, 0x00, 0x00, // Read Input Fields
            ];
            let wire = build_record(2, &body, RecordOptions::default()).unwrap();
            state.apply_record(&wire).unwrap();
            state
        };

        // In-place Retain preserves the embedded display attribute cell while editing surrounding cells.
        let mut state = build_state();
        assert!(state.frame.cells[3].marker.is_some());
        let in_place = Draft {
            fields: vec![FieldDraft {
                start: 2,
                length: 6,
                either_active: None,
                edits: vec![
                    DraftEdit {
                        offset: 0,
                        value: DraftValue::Character('X'),
                    },
                    DraftEdit {
                        offset: 1,
                        value: DraftValue::Retain {
                            source: 1,
                            length: 1,
                        },
                    },
                    DraftEdit {
                        offset: 2,
                        value: DraftValue::Character('Y'),
                    },
                ],
                completion: None,
            }],
            cursor: 2,
            aid: AidKey::Enter,
        };
        let applied = state.commit_draft(&in_place).unwrap();
        assert_eq!(applied.outcome, InputOutcome::Accepted);
        assert_eq!(state.frame.cells[2].host, 0xe7); // 'X'
        assert_eq!(state.frame.cells[3].host, 0x22);
        assert_eq!(
            state.frame.cells[3].marker.map(|attr| attr.raw()),
            Some(0x22)
        );
        assert!(state.frame.cells[3].field_attribute);
        assert_eq!(state.frame.cells[4].host, 0xe8); // 'Y'

        // Moving the embedded display attribute cell (source != edit.offset) must fail.
        let mut state = build_state();
        let moved = Draft {
            fields: vec![FieldDraft {
                start: 2,
                length: 6,
                either_active: None,
                edits: vec![DraftEdit {
                    offset: 2,
                    value: DraftValue::Retain {
                        source: 1,
                        length: 1,
                    },
                }],
                completion: None,
            }],
            cursor: 2,
            aid: AidKey::Enter,
        };
        assert!(matches!(
            state.commit_draft(&moved),
            Err(DisplayError::Encoding)
        ));
    }
}
