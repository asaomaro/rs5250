//! One private scratch owns each transaction; cooperative waits retain one tape and cumulative ledger.
//! DS5250 processCommand/preprocessWCC2 and PS5250 message ownership facts: 20261115-native-display-datastream D7/D8/D15–D18.
use super::{
    DisplayState,
    commands::Reader,
    control::{self, Context},
    effects::{Effect, Effects},
    error::{DisplayError, DisplayResource as D, UnsupportedFeature},
    frame::Frame,
    input::InputStatus,
    limits::Ledger,
    saved,
    transaction::Transaction,
    write,
};
use crate::{model::Bytes, protocol::gds, screen::model::Screen};
use std::sync::Arc;

/// A message wait commits a valid prefix without pretending the rest of the record was applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Complete,
    AwaitingMessageAck,
    AwaitingSystemRequestResponse,
}
/// Owned output and actual effects are independent of the private continuation tape.
pub struct Applied {
    pub screen: Screen,
    pub effects: Box<[Effect]>,
    pub progress: Progress,
    pub status: InputStatus,
    pub aid: super::effects::AidEffects,
}
impl std::fmt::Debug for Applied {
    /// Screen and byte effects have redacted diagnostics; no continuation payload is exposed.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Applied")
            .field("screen", &self.screen)
            .field("effects", &self.effects)
            .field("progress", &self.progress)
            .field("status", &self.status)
            .field("aid", &self.aid)
            .finish()
    }
}
/// Message acknowledgements and interactive Sysreq responses are distinct continuation capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WaitReason {
    Message,
    Sysreq,
}
/// One blocked command records safe structural metadata, never a duplicated command identifier.
#[derive(Clone, Copy)]
struct Wait {
    reason: WaitReason,
    offset: usize,
    wcc: (u8, u8),
}
/// Already-read WCC operands avoid charging one blocked command twice; Arc clones never duplicate tape bytes.
pub(super) struct Pending {
    pub(super) reason: WaitReason,
    pub(super) tape: Arc<[u8]>,
    offset: usize,
    wcc: (u8, u8),
    ledger: Ledger,
    pub(super) partial: Option<Box<[u8]>>,
}
#[cfg(test)]
impl Pending {
    /// Budget measurement must not expose the immutable continuation payload or restart its counters.
    pub(in crate::datastream) fn usage(&self) -> (usize, usize, usize) {
        self.ledger.usage()
    }
}
/// Runner state uses borrowed owners so every nested helper shares one resource history.
struct Run<'a> {
    frame: &'a mut Frame,
    aux: &'a mut super::transaction::Aux,
    ledger: &'a mut Ledger,
    effects: &'a mut Effects,
    partial: &'a mut Option<Box<[u8]>>,
    save_only: bool,
    config: super::DisplayConfig,
    limits: &'a super::limits::DisplayLimits,
}
impl Run<'_> {
    /// Read both WCC bytes before contention, but defer all WCC effects until acknowledgement.
    fn commands(&mut self, reader: &mut Reader<'_>) -> Result<Option<Wait>, DisplayError> {
        while reader.remaining() > 0 {
            let offset = reader.offset();
            if reader.byte(self.ledger)? != 4 {
                return Err(DisplayError::InvalidOrder { offset });
            }
            let command = reader.byte(self.ledger)?;
            self.ledger.command()?;
            if self.save_only && !matches!(command, 2 | 3) {
                return Err(DisplayError::UnsupportedFeature(
                    UnsupportedFeature::Command,
                ));
            }
            if matches!(command, 2 | 3 | 0x12 | 0x13 | 0xf3) {
                self.saved_command(command, reader)?;
                if self.save_only {
                    return Ok(None);
                }
            } else if command == 0x11 {
                let cc1 = reader.byte(self.ledger)?;
                let cc2 = reader.byte(self.ledger)?;
                if self.aux.message.is_some() || self.aux.sysreq.is_some() {
                    return Ok(Some(Wait {
                        reason: if self.aux.message.is_some() {
                            WaitReason::Message
                        } else {
                            WaitReason::Sysreq
                        },
                        offset: reader.offset(),
                        wcc: (cc1, cc2),
                    }));
                }
                if let Some(sense) = write::wtd(
                    reader,
                    self.frame,
                    self.limits,
                    self.ledger,
                    self.config.ccsid,
                    (cc1, cc2),
                    self.aux,
                )? {
                    self.effects.defer_sense(sense);
                }
            } else {
                control::command(
                    command,
                    reader,
                    &mut Context {
                        frame: self.frame,
                        aux: self.aux,
                        config: self.config,
                        limits: self.limits,
                        ledger: self.ledger,
                        effects: self.effects,
                    },
                )?;
            }
            if self.effects.has_sense() {
                return Ok(None);
            }
        }
        Ok(None)
    }
}
/// The existing GDS builder owns header validity; all prospective reply storage is reserved before it allocates.
fn saved_reply(
    opcode: u8,
    body: &[u8],
    limits: &super::limits::DisplayLimits,
    ledger: &mut Ledger,
    effects: &mut Effects,
) -> Result<(), DisplayError> {
    let count = limits.checked_add(D::ReplyBytes, body.len(), 10)?;
    ledger.reserve(count)?;
    ledger
        .screen
        .charge(crate::screen::error::ScreenResource::Work, body.len())?;
    let bytes = gds::build_record(
        opcode,
        body,
        gds::RecordOptions {
            flag2: 0x80,
            ..Default::default()
        },
    )
    .map_err(|_| DisplayError::InvalidSavedPayload)?;
    effects.push(Effect::SendRecord(Bytes::new(bytes)), limits, ledger)
}
impl Run<'_> {
    /// Save snapshots selected physical ownership; restore validates its entire native frame before materializing arrays.
    fn saved_command(&mut self, command: u8, reader: &mut Reader<'_>) -> Result<(), DisplayError> {
        match command {
            2 | 3 => {
                let pending = self.frame.controls.pending_aid;
                if self.frame.selections.fields.iter().any(|field| field.live)
                    || (pending != 0 && crate::aid_keys::aid_key_for_code(pending).is_none())
                {
                    return Err(DisplayError::UnsupportedFeature(
                        UnsupportedFeature::SelectionSnapshot,
                    ));
                }
                let region = if command == 3 {
                    let b = reader.bytes(5, self.ledger)?;
                    saved::Region::partial(self.frame, [b[0], b[1], b[2], b[3], b[4]])?
                } else {
                    saved::Region::full(self.frame)
                };
                if self.aux.message.is_some() {
                    control::acknowledge(
                        self.frame,
                        &mut self.aux.message,
                        self.limits,
                        self.ledger,
                        self.effects,
                    )?;
                }
                if command == 3 {
                    control::finish(self.frame, self.limits, self.ledger, self.effects)?;
                }
                let payload =
                    saved::encode(self.frame, region, self.config, self.limits, self.ledger)?;
                let prefix = if command == 3 { 8 } else { 2 };
                let len = payload
                    .len()
                    .checked_add(prefix)
                    .ok_or(DisplayError::InvalidSavedPayload)?;
                if command == 3 && payload.len() > usize::from(u16::MAX) {
                    return Err(DisplayError::InvalidSavedPayload);
                }
                if command == 3 {
                    if let Some(old) = self.partial.take() {
                        self.ledger.remove_aux(old.len())?;
                    }
                    self.ledger
                        .add_aux(len, self.frame.physical_len(), self.frame.fields.len())?;
                }
                self.ledger.reserve(len)?;
                self.ledger
                    .screen
                    .charge(crate::screen::error::ScreenResource::Work, len)?;
                let mut body = Vec::with_capacity(len);
                if command == 3 {
                    body.extend_from_slice(&[4, 0x13, 0, 0, 4, 0x13]);
                    body.extend_from_slice(&(payload.len() as u16).to_be_bytes());
                } else {
                    body.extend_from_slice(&[4, 0x12]);
                }
                body.extend_from_slice(&payload);
                if command == 3 {
                    *self.partial = Some(body.into_boxed_slice());
                } else {
                    saved_reply(
                        self.frame.controls.opcode,
                        &body,
                        self.limits,
                        self.ledger,
                        self.effects,
                    )?;
                }
            }
            0x12 | 0x13 => {
                let outer = if command == 0x13 {
                    Some(usize::from(reader.word(self.ledger)?))
                } else {
                    None
                };
                if outer == Some(0) {
                    return Ok(());
                }
                let bytes = reader.window(outer.unwrap_or(reader.remaining()))?;
                let plan = saved::plan(
                    bytes,
                    self.config,
                    self.limits,
                    self.ledger,
                    self.frame.physical_len(),
                )?;
                let total = plan.total;
                if outer.is_some_and(|n| n != total) {
                    return Err(DisplayError::InvalidSavedPayload);
                }
                if self.aux.message.is_some() && plan.geometry != self.frame.geometry {
                    return Err(DisplayError::UnsupportedFeature(
                        UnsupportedFeature::NestedMessage,
                    ));
                }
                self.ledger.check_retained_with_visuals(
                    self.frame.physical_len().max(plan.geometry.len()),
                    plan.field_count,
                    plan.grid_bytes(self.limits)?,
                    plan.window_bytes(self.limits)?,
                    self.frame.selection_bytes(),
                )?;
                let decoded = saved::decode(plan, self.limits, self.ledger)?;
                saved::restore(decoded, self.frame, self.config, self.limits, self.ledger)?;
                // Selection state cannot be restored by the current schema until its dedicated tail is wired.
                super::selection::clear(self.frame, self.ledger);
                self.aux.synchronize(self.limits, self.ledger)?;
                reader.advance(total)?;
            }
            0xf3 => {
                let at = reader.offset();
                let length = usize::from(reader.word(self.ledger)?);
                if length < 4 {
                    return Err(DisplayError::InvalidOrder { offset: at });
                }
                let data = reader.bytes(length - 2, self.ledger)?;
                if data[0] != 0xd9 {
                    return Err(DisplayError::UnsupportedFeature(
                        UnsupportedFeature::Command,
                    ));
                }
                use super::effects::QueryKind;
                let query = match data[1] {
                    0x70 => {
                        let mode = *data.get(2).ok_or(DisplayError::Truncated { offset: at })?;
                        if mode == 0 {
                            Some(QueryKind::DeviceCapabilities)
                        } else {
                            None
                        }
                    }
                    0x71 => None,
                    0x72 => {
                        if length == 6 {
                            if data[2] & 0x80 != 0 {
                                // ACS DS5250::processWSF rejects a reply-shaped query with sense.
                                self.effects.defer_sense(0x1005_0112);
                                None
                            } else if data[2] & 0x40 != 0 && data[3] == 0 {
                                Some(QueryKind::Unicode)
                            } else {
                                Some(QueryKind::CharsetSummary)
                            }
                        } else {
                            // DS5250 query72 only replies for length six; other complete lengths still clear READ (F55).
                            None
                        }
                    }
                    _ => {
                        return Err(DisplayError::UnsupportedFeature(
                            UnsupportedFeature::Command,
                        ));
                    }
                };
                self.frame.controls.pending_read = 0;
                self.frame.controls.read_pending = false;
                if let Some(kind) = query {
                    self.effects
                        .push(Effect::QueryRequest(kind), self.limits, self.ledger)?;
                }
            }
            _ => {
                return Err(DisplayError::UnsupportedFeature(
                    UnsupportedFeature::Command,
                ));
            }
        }
        Ok(())
    }
}

impl DisplayState {
    /// Interactive Sysreq keys share the suspended record's cumulative budget; ordinary inputs start a new ledger.
    pub(super) fn input_transaction(&self, bytes: usize) -> Result<Transaction, DisplayError> {
        let mut ledger = if let Some(p) = &self.pending {
            p.ledger.clone()
        } else {
            let mut l = Ledger::new(self.limits, self.owned_bytes()?)?;
            l.set_aux(self.aux.bytes(&self.limits)?);
            l
        };
        ledger.input(bytes)?;
        ledger.command()?;
        Transaction::with_ledger(self, ledger)
    }
    /// Resume already-read WCC operands exactly once without replaying GDS prelude or processCommand reset.
    fn resume_trial(&self, trial: &mut Transaction) -> Result<Option<Wait>, DisplayError> {
        let pending = self.pending.as_ref().ok_or(DisplayError::InvalidFrame)?;
        if trial.aux.message.is_some() || trial.aux.sysreq.is_some() {
            return Ok(Some(Wait {
                offset: pending.offset,
                wcc: pending.wcc,
                reason: if trial.aux.message.is_some() {
                    WaitReason::Message
                } else {
                    WaitReason::Sysreq
                },
            }));
        }
        let mut reader = Reader::new(&pending.tape[pending.offset..], pending.offset);
        if let Some(sense) = write::wtd(
            &mut reader,
            &mut trial.frame,
            &self.limits,
            &mut trial.ledger,
            self.config.ccsid,
            (pending.wcc.0, pending.wcc.1),
            &mut trial.aux,
        )? {
            trial.effects.defer_sense(sense);
            return Ok(None);
        }
        Run {
            frame: &mut trial.frame,
            aux: &mut trial.aux,
            ledger: &mut trial.ledger,
            effects: &mut trial.effects,
            partial: &mut trial.partial,
            save_only: false,
            config: self.config,
            limits: &self.limits,
        }
        .commands(&mut reader)
    }
    /// An input while Sysreq waits either publishes another overlay prefix or releases the same immutable tape.
    pub(super) fn finish_sysreq_input(
        &mut self,
        mut trial: Transaction,
    ) -> Result<Applied, DisplayError> {
        let tape = Arc::clone(
            &self
                .pending
                .as_ref()
                .ok_or(DisplayError::InvalidFrame)?
                .tape,
        );
        let released = trial.aux.sysreq.is_none();
        let blocked = if released {
            self.resume_trial(&mut trial)?
        } else {
            let p = self.pending.as_ref().ok_or(DisplayError::InvalidFrame)?;
            Some(Wait {
                offset: p.offset,
                wcc: p.wcc,
                reason: WaitReason::Sysreq,
            })
        };
        if blocked.is_none() {
            trial.ledger.remove_aux(tape.len())?;
        }
        self.publish(trial, blocked, None, Some(tape), released)
    }
    /// New records cannot replace a suspended tape. Any rejected new transaction preserves all original state.
    pub fn apply_record(&mut self, record: &[u8]) -> Result<Applied, DisplayError> {
        if self.pending.is_some() {
            return Err(DisplayError::Busy);
        }
        self.limits.check(D::InputBytes, record.len())?;
        let parsed = gds::parse_record_core(record).map_err(|_| DisplayError::MalformedRecord)?;
        if parsed.flag2 != 0 || parsed.reserved.iter().any(|&b| b != 0) {
            return Err(DisplayError::UnsupportedFeature(
                UnsupportedFeature::RecordHeader,
            ));
        }
        if parsed.raw_flag1 & !0x18 != 0 {
            return Err(DisplayError::UnsupportedFeature(
                UnsupportedFeature::RecordHeader,
            ));
        }
        let Transaction {
            mut frame,
            mut aux,
            mut ledger,
            mut effects,
            mut partial,
        } = Transaction::begin(self, record.len())?;
        let previous_opcode = frame.controls.opcode;
        frame.controls.opcode = parsed.opcode;
        let commands = match parsed.opcode {
            0 => false,
            1 | 3 => {
                frame.controls.read_imm = 0;
                frame.controls.pending_read = if parsed.raw_flag1 & 0x10 == 0 {
                    6
                } else if parsed.raw_flag1 & 8 != 0 {
                    7
                } else {
                    9
                };
                true
            }
            9 => {
                frame.controls.pending_read = 9;
                true
            }
            2 | 4 | 5 => true,
            // DS5250::tokenizeData dispatches these screen opcodes only when a body exists.
            8 | 13..=17 => !parsed.data.is_empty(),
            6 | 7 => {
                frame.controls.read_imm = parsed.opcode;
                super::reply::field_read(
                    &mut frame,
                    parsed.opcode,
                    0,
                    (self.config.ccsid, &aux),
                    &self.limits,
                    &mut ledger,
                    &mut effects,
                )?;
                if parsed.opcode == 7 {
                    frame.controls.read_imm = 0;
                }
                true
            }
            10 => {
                frame.controls.pending_read = 0;
                frame.controls.read_pending = false;
                self.limits.check(D::ReplyBytes, 10)?;
                ledger.reserve(10)?;
                let bytes = gds::build_record(
                    10,
                    &[],
                    gds::RecordOptions {
                        flag2: 0,
                        ..Default::default()
                    },
                )
                .map_err(|_| DisplayError::MalformedRecord)?;
                effects.push(
                    Effect::SendRecord(Bytes::new(bytes)),
                    &self.limits,
                    &mut ledger,
                )?;
                false
            }
            11 | 12 => {
                let on = parsed.opcode == 11;
                frame.controls.message_waiting = on;
                frame.controls.opcode = previous_opcode;
                effects.push(Effect::MessageWaiting(on), &self.limits, &mut ledger)?;
                false
            }
            _ => return Err(DisplayError::UnsupportedFeature(UnsupportedFeature::Opcode)),
        };
        let direct_save =
            parsed.opcode == 4 && parsed.data.len() >= 4 && parsed.data.starts_with(&[4, 2]);
        let blocked = if commands {
            if !direct_save {
                frame.controls.keyboard_changed = false;
                frame.controls.pending_cc2 = 0;
                frame.controls.preprocessed = false;
            }
            let base = record.len() - parsed.data.len();
            let mut reader = Reader::new(parsed.data, base);
            if matches!(parsed.opcode, 2 | 5) {
                while reader.remaining() > 0 && reader.peek(&mut ledger)? != 4 {
                    reader.byte(&mut ledger)?;
                }
                if reader.remaining() == 0 {
                    return Err(DisplayError::MalformedRecord);
                }
            }
            Run {
                frame: &mut frame,
                aux: &mut aux,
                ledger: &mut ledger,
                effects: &mut effects,
                partial: &mut partial,
                save_only: direct_save,
                config: self.config,
                limits: &self.limits,
            }
            .commands(&mut reader)?
        } else {
            None
        };
        self.publish(
            Transaction {
                frame,
                aux,
                ledger,
                effects,
                partial,
            },
            blocked,
            Some(record),
            None,
            commands && !direct_save,
        )
    }
    /// A failed acknowledgement never commits a restored row, tape offset or partially consumed counters.
    /// ContinuationFailed is a fatal disposition for the Session caller; it must not retry the same tape.
    pub fn acknowledge_message(&mut self) -> Result<Applied, DisplayError> {
        if self.aux.message.is_none() {
            return Err(DisplayError::NotAwaitingMessage);
        }
        let resumed = self.pending.is_some();
        let result = self.acknowledge_inner();
        if resumed {
            result.map_err(DisplayError::fatal_continuation)
        } else {
            result
        }
    }
    /// Keep the original continuation untouched until restore, execution, output and all limits succeed together.
    fn acknowledge_inner(&mut self) -> Result<Applied, DisplayError> {
        let ledger = if let Some(pending) = &self.pending {
            pending.ledger.clone()
        } else {
            let mut ledger = Ledger::new(self.limits, self.owned_bytes()?)?;
            ledger.set_aux(self.aux.bytes(&self.limits)?);
            ledger
        };
        let Transaction {
            mut frame,
            mut aux,
            mut ledger,
            mut effects,
            partial,
        } = Transaction::with_ledger(self, ledger)?;
        control::acknowledge(
            &mut frame,
            &mut aux.message,
            &self.limits,
            &mut ledger,
            &mut effects,
        )?;
        let tape = self.pending.as_ref().map(|p| Arc::clone(&p.tape));
        let mut trial = Transaction {
            frame,
            aux,
            ledger,
            effects,
            partial,
        };
        let blocked = if tape.is_some() {
            self.resume_trial(&mut trial)?
        } else {
            None
        };
        let Transaction {
            frame,
            aux,
            mut ledger,
            effects,
            partial,
        } = trial;
        if blocked.is_none()
            && let Some(tape) = &tape
        {
            ledger.remove_aux(tape.len())?;
        }
        let command_footer = tape.is_some();
        self.publish(
            Transaction {
                frame,
                aux,
                ledger,
                effects,
                partial,
            },
            blocked,
            None,
            tape,
            command_footer,
        )
    }
    /// Prefixes do not flush deferred WCC effects or unlock. Complete output is preflighted before state commit.
    fn publish(
        &mut self,
        trial: Transaction,
        blocked: Option<Wait>,
        record: Option<&[u8]>,
        tape: Option<Arc<[u8]>>,
        command_footer: bool,
    ) -> Result<Applied, DisplayError> {
        let Transaction {
            mut frame,
            aux,
            mut ledger,
            mut effects,
            mut partial,
        } = trial;
        if blocked.is_none() {
            // Only processCommand owns checkPendingAid; no-op/message/direct-save and stand-alone ack do not dispatch it.
            if command_footer {
                super::reply::queued_aid(
                    &mut frame,
                    self.config.ccsid,
                    &self.limits,
                    &mut ledger,
                    &mut effects,
                    &aux,
                )?;
            }
            control::finish(&mut frame, &self.limits, &mut ledger, &mut effects)?;
            if let Some(body) = partial.take() {
                ledger.remove_aux(body.len())?;
                saved_reply(
                    frame.controls.opcode,
                    &body,
                    &self.limits,
                    &mut ledger,
                    &mut effects,
                )?;
            }
            effects.finish_sense(&self.limits, &mut ledger)?;
        }
        if blocked.is_none() {
            super::text::translate(&mut frame, self.config.ccsid, &mut ledger)?;
            if record.is_some() || tape.is_some() {
                frame.recompose_grid(&mut ledger);
            }
        }
        write::finalize(&mut frame, &mut ledger)?;
        let tape = if blocked.is_some() {
            if let Some(tape) = tape {
                Some(tape)
            } else {
                let record = record.ok_or(DisplayError::InvalidFrame)?;
                ledger.add_aux(record.len(), frame.physical_len(), frame.fields.len())?;
                ledger.reserve(record.len())?;
                ledger
                    .screen
                    .charge(crate::screen::error::ScreenResource::Work, record.len())?;
                Some(Arc::<[u8]>::from(record))
            }
        } else {
            None
        };
        let mut trial = Transaction {
            frame,
            aux,
            ledger,
            effects,
            partial,
        };
        let screen = trial.project(&self.limits)?;
        if blocked.is_none() {
            control::end_of_record(&mut trial.frame);
        }
        let status = trial.status();
        let Transaction {
            frame,
            aux,
            ledger,
            effects,
            partial,
        } = trial;
        let progress = match blocked.map(|w| w.reason) {
            Some(WaitReason::Message) => Progress::AwaitingMessageAck,
            Some(WaitReason::Sysreq) => Progress::AwaitingSystemRequestResponse,
            None => Progress::Complete,
        };
        let pending = if let Some(Wait {
            offset,
            wcc,
            reason,
        }) = blocked
        {
            Some(Pending {
                reason,
                tape: tape.ok_or(DisplayError::InvalidFrame)?,
                offset,
                wcc,
                ledger,
                partial,
            })
        } else {
            None
        };
        let aid = effects.aid(frame.controls.pending_aid_id);
        self.frame = frame;
        self.aux = aux;
        self.pending = pending;
        Ok(Applied {
            screen,
            effects: effects.into_boxed(),
            progress,
            status,
            aid,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, limits::DisplayLimits},
        protocol::gds::{RecordOptions, build_record},
        screen::limits::ScreenLimits,
        terminal_type::ScreenSize,
    };
    use serde_json::Value;

    /// Expand only saved numeric planes; this does not call ACS or recreate expected state from native output.
    fn expand(row: &Value, key: &str) -> Vec<u16> {
        row[key]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| {
                std::iter::repeat_n(
                    r[1].as_u64().unwrap() as u16,
                    r[0].as_u64().unwrap() as usize,
                )
            })
            .collect()
    }
    /// Check private host retention and actual control values without exposing test-only public APIs.
    fn check_case(row: &Value) {
        let input: Vec<u8> = row["input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        let record = build_record(2, &input, RecordOptions::default()).unwrap();
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let applied = state
            .apply_record(&record)
            .unwrap_or_else(|e| panic!("case {}: {e}", row["id"]));
        assert_eq!(
            state
                .frame
                .cells
                .iter()
                .map(|c| u16::from(c.host))
                .collect::<Vec<_>>(),
            expand(row, "HostPlane"),
            "host {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.cursor,
            row["cursor"].as_u64().unwrap() as usize,
            "cursor {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.write_address,
            row["sba"].as_u64().unwrap() as usize,
            "sba {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.keyboard_locked,
            row["keyboardLocked"].as_bool().unwrap(),
            "lock {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.ic.map(|v| v as i64).unwrap_or(-1),
            row["WTD_IC_addr"].as_i64().unwrap(),
            "ic {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.mc.map(|v| v as i64).unwrap_or(-1),
            row["WTD_MC_addr"].as_i64().unwrap(),
            "mc {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.pending_cc2,
            row["pendingCCbyte2"].as_u64().unwrap() as u8,
            "pendingCC2 {}",
            row["id"]
        );
        for (i, key) in ["SOH_Byte5", "SOH_Byte6", "SOH_Byte7"]
            .into_iter()
            .enumerate()
        {
            if let Some(value) = row[key].as_i64() {
                assert_eq!(state.frame.controls.pf_keys[i], value as u8);
            }
        }
        assert_eq!(
            state.frame.controls.message_row,
            row["SOH_msgline_num"].as_u64().unwrap() as usize
        );
        let fields: Vec<[usize; 3]> = state
            .frame
            .fields
            .iter()
            .map(|f| {
                [
                    f.spec.start,
                    f.spec.start + f.spec.len - 1,
                    usize::from(f.spec.ffw.raw()),
                ]
            })
            .collect();
        let expected: Vec<[usize; 3]> = row["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                [
                    f[0].as_u64().unwrap() as usize,
                    f[1].as_u64().unwrap() as usize,
                    f[2].as_u64().unwrap() as usize,
                ]
            })
            .collect();
        assert_eq!(fields, expected, "fields {}", row["id"]);
        let public = applied.screen.snapshot(&ScreenLimits::default()).unwrap();
        match row["id"].as_str().unwrap() {
            "sf_hidden_to_visible" => assert!(matches!(
                public.cells()[82].content,
                crate::screen::model::PublicContent::Glyph { ch: 'A', .. }
            )),
            "sf_before_hidden" => assert_eq!(
                public.cells()[82].content,
                crate::screen::model::PublicContent::Blank
            ),
            "sf_zero_then_visible_marker" => assert!(matches!(
                public.cells()[1].content,
                crate::screen::model::PublicContent::Glyph { ch: 'B', .. }
            )),
            "sf_zero_then_hidden_marker" => assert_eq!(
                public.cells()[1].content,
                crate::screen::model::PublicContent::Blank
            ),
            _ => (),
        }
        assert_eq!(applied.screen.geometry(), state.frame.geometry);
    }
    /// Initial-state targets avoid treating explicit CU as constructor behavior.
    #[test]
    fn wtd_and_field_updates_match_independent_initial_state_numeric_targets() {
        let mut count = 0;
        for source in [
            include_str!("../../tests/data/display-wtd-initial.json"),
            include_str!("../../tests/data/display-field-initial.json"),
        ] {
            let data: Value = serde_json::from_str(source).unwrap();
            for row in data["cases"].as_array().unwrap() {
                check_case(row);
                count += 1;
            }
        }
        assert_eq!(count, 49);
    }
    /// Boundary targets distinguish accepted orders from intentionally unsupported extensions and safe failures.
    #[test]
    fn soh_erase_sba_and_reused_attribute_boundaries_are_explicit() {
        let data: Value = serde_json::from_str(include_str!(
            "../../tests/data/display-order-boundaries.json"
        ))
        .unwrap();
        let mut ok = 0;
        let mut refused = 0;
        for row in data["cases"].as_array().unwrap() {
            let id = row["id"].as_str().unwrap();
            let expected = match id {
                "soh_len_5" | "soh_len_6" => Some("unsupported"),
                "sba_zero_then_text" | "sba_zero_end" | "ea_double" => Some("address"),
                "ea_1" | "ea_2" | "ea_5" => Some("order"),
                _ => None,
            };
            if let Some(kind) = expected {
                let input: Vec<u8> = row["input"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_u64().unwrap() as u8)
                    .collect();
                let mut state = DisplayState::new(
                    DisplayConfig {
                        ccsid: 37,
                        alternate: ScreenSize::Size24x80,
                    },
                    DisplayLimits::default(),
                )
                .unwrap();
                let result =
                    state.apply_record(&build_record(2, &input, RecordOptions::default()).unwrap());
                match kind {
                    "unsupported" => {
                        assert!(matches!(result, Err(DisplayError::UnsupportedFeature(_))))
                    }
                    "address" => {
                        assert!(matches!(result, Err(DisplayError::InvalidAddress { .. })))
                    }
                    _ => assert!(matches!(result, Err(DisplayError::InvalidOrder { .. }))),
                }
                assert!(state.frame.cells.iter().all(|c| c.host == 0));
                refused += 1;
            } else {
                check_case(row);
                ok += 1;
            }
        }
        assert_eq!((ok, refused), (13, 8));
    }
}

#[cfg(test)]
mod transaction_tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, frame::retained_bytes, limits::DisplayLimits},
        protocol::gds::{RecordOptions, build_record},
        screen::{limits::ScreenLimits, model::CellSpec},
        terminal_type::ScreenSize,
    };

    /// Exact working reservation includes original owner, complete scratch, and the owned Applied projection.
    #[test]
    fn transaction_reserves_simultaneous_ownership_before_commit() {
        let limits = DisplayLimits::default();
        let retained = retained_bytes(&limits, 1920, 0).unwrap();
        let output = size_of::<Applied>() + 1920 * (size_of::<CellSpec>() + size_of::<bool>());
        let record = build_record(2, &[4, 17, 0, 0, 193], RecordOptions::default()).unwrap();
        for (working, ok) in [
            (2 * retained + output, true),
            (2 * retained + output - 1, false),
        ] {
            let mut state = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: ScreenSize::Size24x80,
                },
                DisplayLimits {
                    max_working_bytes: working,
                    ..limits
                },
            )
            .unwrap();
            assert_eq!(state.apply_record(&record).is_ok(), ok);
            assert_eq!(state.frame.cells[0].host, if ok { 193 } else { 0 });
        }
    }

    /// A later local zero mask clears earlier no-default-move, while IC cancels a pending MC independently.
    #[test]
    fn zero_wcc_cursor_state_and_soh_clear_keep_their_actual_lifetimes() {
        let limits = DisplayLimits::default();
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            limits,
        )
        .unwrap();
        let body = [4, 17, 0, 0, 193, 4, 17, 0, 0, 29, 64, 0, 136, 255, 32, 0, 4];
        state
            .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        assert_eq!(state.frame.controls.pending_cc2, 0);
        assert_eq!(state.frame.controls.cursor, 1);
        assert!(state.frame.navigation.cursor_progress);
        let body = [4, 17, 0, 0, 20, 2, 3, 19, 3, 4, 193];
        state
            .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        assert_eq!(state.frame.controls.ic, Some(163));
        assert_eq!(state.frame.controls.mc, None);
        assert_eq!(state.frame.controls.home, 163);
        let body = [4, 17, 0, 0, 1, 7, 16, 0, 0, 12, 129, 64, 2];
        state
            .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        assert!(state.frame.fields.is_empty());
        assert!(state.frame.navigation.cursor_progress);
        assert!(state.frame.controls.cursor_move_input);
        assert_eq!(state.frame.controls.pf_keys, [129, 64, 2]);
        assert_eq!(state.frame.controls.message_row, 12);
        assert_eq!(state.frame.controls.ic, None);
        assert_eq!(state.frame.controls.mc, None);
        assert!(state.screen(&ScreenLimits::default()).is_ok());
    }
}

#[cfg(test)]
mod literal_boundary_tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, limits::DisplayLimits},
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };
    use serde_json::Value;
    /// Expand recorded numeric planes without applying a native text conversion to their expected values.
    fn plane(row: &Value, key: &str) -> Vec<u16> {
        row[key]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| {
                std::iter::repeat_n(
                    r[1].as_u64().unwrap() as u16,
                    r[0].as_u64().unwrap() as usize,
                )
            })
            .collect()
    }
    /// Control display facts are distinct from generic EBCDIC codec mappings and raw-byte identity.
    #[test]
    fn all_literal_controls_preserve_raw_with_the_limited_first07_exception() {
        let data: Value =
            serde_json::from_str(include_str!("../../tests/data/display-controls.json")).unwrap();
        let mut count = 0;
        let mut exceptions = 0;
        for row in data["cases"].as_array().unwrap() {
            let body: Vec<u8> = row["input"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap() as u8)
                .collect();
            let limits = DisplayLimits::default();
            let mut state = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: ScreenSize::Size24x80,
                },
                limits,
            )
            .unwrap();
            let applied = state
                .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
                .unwrap();
            let observed = plane(row, "HostPlane");
            let actual: Vec<u16> = state
                .frame
                .cells
                .iter()
                .map(|c| u16::from(c.host))
                .collect();
            if row["TextPlane"][0][1] == 127 && observed[0] == 32 {
                assert_eq!(actual[0], 7);
                assert_eq!(&actual[1..], &observed[1..]);
                exceptions += 1;
            } else {
                assert_eq!(actual, observed);
            }
            let expected: String = plane(row, "TextPlane")
                .into_iter()
                .map(|u| {
                    if u == 0 {
                        ' '
                    } else {
                        char::from_u32(u32::from(u)).unwrap()
                    }
                })
                .collect();
            assert_eq!(
                applied.screen.text(&limits.screen).unwrap(),
                expected,
                "{}",
                row["id"]
            );
            count += 1;
        }
        assert_eq!(count, 36);
        assert_eq!(exceptions, 3);
    }
    /// Literal/TD runs reject end overflow atomically; a real order boundary permits the next run to start at zero.
    #[test]
    fn final_plane_runs_and_erase_addresses_match_the_saved_boundaries() {
        let data: Value =
            serde_json::from_str(include_str!("../../tests/data/display-plane-end.json")).unwrap();
        let mut pass = 0;
        let mut refused = 0;
        for row in data["cases"].as_array().unwrap() {
            let body: Vec<u8> = row["input"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap() as u8)
                .collect();
            let limits = DisplayLimits::default();
            let mut state = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: ScreenSize::Size24x80,
                },
                limits,
            )
            .unwrap();
            let result =
                state.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap());
            if row["exception"].is_null() {
                result.unwrap();
                assert_eq!(
                    state
                        .frame
                        .cells
                        .iter()
                        .map(|c| u16::from(c.host))
                        .collect::<Vec<_>>(),
                    plane(row, "HostPlane")
                );
                assert_eq!(
                    state.frame.controls.write_address,
                    row["sba"].as_u64().unwrap() as usize
                );
                pass += 1;
            } else {
                assert!(matches!(result, Err(DisplayError::InvalidAddress { .. })));
                assert!(state.frame.cells.iter().all(|c| c.host == 0));
                refused += 1;
            }
        }
        assert_eq!((pass, refused), (6, 3));
    }
}

#[cfg(test)]
mod saved_geometry_tests {
    use super::*;
    use crate::{
        datastream::{
            DisplayConfig,
            frame::{DbcsRole, Translated},
            limits::DisplayLimits,
        },
        terminal_type::ScreenSize,
    };
    /// CU retains the exact pending interval; EOR must translate the real flat tail after the SO at 1919 may have been cleared.
    #[test]
    fn inactive_tail_dirty_timing_matches_four_independent_numeric_cases() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/display-inactive-dirty.json"))
                .unwrap();
        let cases = data["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 4);
        for row in cases {
            let config = DisplayConfig {
                ccsid: row["ccsid"].as_u64().unwrap() as u32,
                alternate: ScreenSize::Size27x132,
            };
            let limits = DisplayLimits::default();
            let mut state = DisplayState::new(config, limits).unwrap();
            let start = row["start"].as_u64().unwrap() as usize;
            let body = [
                4,
                0x20,
                0,
                4,
                17,
                0,
                0,
                17,
                (start / 132 + 1) as u8,
                (start % 132 + 1) as u8,
                14,
                65,
                66,
                15,
                4,
                0x40,
            ];
            let mut reader = Reader::new(&body, 0);
            let mut ledger = Ledger::new(limits, 0).unwrap();
            let mut effects = Effects::new();
            let mut partial = None;
            Run {
                frame: &mut state.frame,
                aux: &mut state.aux,
                ledger: &mut ledger,
                effects: &mut effects,
                partial: &mut partial,
                save_only: false,
                config,
                limits: &limits,
            }
            .commands(&mut reader)
            .unwrap();
            for (phase, translate) in [("before_eor", false), ("after_eor", true)] {
                if translate {
                    super::super::text::translate(&mut state.frame, config.ccsid, &mut ledger)
                        .unwrap();
                }
                let expected = &row[phase];
                for offset in 0..4 {
                    let c = state.frame.physical(start + offset).unwrap();
                    assert_eq!(
                        u64::from(c.host),
                        expected["HostPlane"][offset].as_u64().unwrap()
                    );
                    let text = match c.translated {
                        Translated::Scalar(ch) => u32::from(ch),
                        Translated::WireUnit(unit) => u32::from(unit),
                    };
                    assert_eq!(
                        u64::from(text),
                        expected["TextPlane"][offset].as_u64().unwrap(),
                        "{} {start} {offset} {phase}",
                        config.ccsid
                    );
                    let role = match c.dbcs {
                        DbcsRole::None => 0,
                        DbcsRole::Lead => 192,
                        DbcsRole::Trail => 128,
                        DbcsRole::ShiftOut => 32,
                        DbcsRole::ShiftIn => 16,
                        _ => panic!("unexpected role"),
                    };
                    assert_eq!(role, expected["DBCSPlane"][offset].as_u64().unwrap());
                }
                let dirty = state.frame.dirty;
                assert_eq!(
                    dirty.map(|x| x.0 as i64).unwrap_or(-1),
                    expected["dirtyStart"].as_i64().unwrap()
                );
                assert_eq!(
                    dirty.map_or(0, |x| x.1),
                    expected["dirtyEnd"].as_u64().unwrap() as usize
                );
            }
        }
    }
}

#[cfg(test)]
mod direct_save_context_tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, limits::DisplayLimits},
        terminal_type::ScreenSize,
    };
    /// The GDS4 direct prefix bypasses processCommand reset; short full and partial save take the ordinary command path.
    #[test]
    fn direct_save_preserves_context_but_generic_save_resets_it() {
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        state
            .apply_record(
                &gds::build_record(2, &[4, 17, 32, 7, 193], gds::RecordOptions::default()).unwrap(),
            )
            .unwrap();
        assert_eq!(state.frame.controls.pending_cc2 & 7, 7);
        assert!(state.frame.controls.keyboard_changed);
        state
            .apply_record(
                &gds::build_record(4, &[4, 2, 4, 0x62], gds::RecordOptions::default()).unwrap(),
            )
            .unwrap();
        assert_eq!(state.frame.controls.pending_cc2 & 7, 7);
        assert!(state.frame.controls.keyboard_changed);
        state
            .apply_record(&gds::build_record(4, &[4, 2], gds::RecordOptions::default()).unwrap())
            .unwrap();
        assert_eq!(state.frame.controls.pending_cc2, 0);
        assert!(!state.frame.controls.keyboard_changed);
    }
}

#[cfg(test)]
mod inactive_restore_facts {
    use super::*;
    use crate::{
        datastream::{
            DisplayConfig,
            frame::{DbcsRole, Translated},
            limits::DisplayLimits,
        },
        terminal_type::ScreenSize,
    };
    /// Native direct restore resolves the actual interval before copying, preserving all four observed final tail states without source row replay.
    #[test]
    fn full_normal_restore_preserves_four_numeric_inactive_dirty_results() {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/data/display-inactive-restore-dirty.json"
        ))
        .unwrap();
        let rows = data["cases"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        for row in rows {
            let config = DisplayConfig {
                ccsid: row["ccsid"].as_u64().unwrap() as u32,
                alternate: ScreenSize::Size27x132,
            };
            let limits = DisplayLimits::default();
            let mut state = DisplayState::new(config, limits).unwrap();
            let saved = state
                .apply_record(
                    &gds::build_record(2, &[4, 2], gds::RecordOptions::default()).unwrap(),
                )
                .unwrap();
            let saved = saved
                .effects
                .iter()
                .find_map(|e| {
                    if let Effect::SendRecord(bytes) = e {
                        Some(bytes.as_slice())
                    } else {
                        None
                    }
                })
                .unwrap();
            let restore = gds::parse_record(saved).unwrap().data;
            let start = row["start"].as_u64().unwrap() as usize;
            let mut body = vec![
                4,
                0x20,
                0,
                4,
                17,
                0,
                0,
                17,
                (start / 132 + 1) as u8,
                (start % 132 + 1) as u8,
                14,
                65,
                66,
                15,
                4,
                0x40,
            ];
            body.extend_from_slice(restore);
            state
                .apply_record(&gds::build_record(2, &body, gds::RecordOptions::default()).unwrap())
                .unwrap();
            let expected = &row["after_eor"];
            for offset in 0..4 {
                let cell = state.frame.physical(start + offset).unwrap();
                assert_eq!(
                    u64::from(cell.host),
                    expected["HostPlane"][offset].as_u64().unwrap()
                );
                let value = match cell.translated {
                    Translated::Scalar(ch) => u32::from(ch),
                    Translated::WireUnit(unit) => u32::from(unit),
                };
                if start + offset < state.frame.geometry.len() {
                    // Native saved Null remains a typed Null; the source's row replay normalizes its display cache to space.
                    assert_eq!(cell.host, 0);
                    assert!(matches!(cell.translated, Translated::WireUnit(0)));
                    assert_eq!(expected["TextPlane"][offset], 32);
                } else {
                    assert_eq!(
                        u64::from(value),
                        expected["TextPlane"][offset].as_u64().unwrap()
                    );
                }
                let role = match cell.dbcs {
                    DbcsRole::None => 0,
                    DbcsRole::Lead => 192,
                    DbcsRole::Trail => 128,
                    DbcsRole::ShiftOut => 32,
                    DbcsRole::ShiftIn => 16,
                    _ => panic!("unexpected role"),
                };
                assert_eq!(role, expected["DBCSPlane"][offset].as_u64().unwrap());
            }
            assert_eq!(state.frame.dirty, None);
        }
    }
}
