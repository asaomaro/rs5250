//! One private scratch owns each transaction; cooperative waits retain one tape and cumulative ledger.
//! DS5250 processCommand/preprocessWCC2 and PS5250 message ownership facts: 20261115-native-display-datastream D7/D8/D15–D18.
use super::{
    DisplayState,
    commands::Reader,
    control::{self, Context, SavedMessage},
    effects::{Effect, Effects, ReadKind},
    error::{DisplayError, DisplayResource as D, UnsupportedFeature},
    frame::Frame,
    limits::Ledger,
    projection, write,
};
use crate::{model::Bytes, protocol::gds, screen::model::Screen};
use std::sync::Arc;

/// A message wait commits a valid prefix without pretending the rest of the record was applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Complete,
    AwaitingMessageAck,
}
/// Owned output and actual effects are independent of the private continuation tape.
pub struct Applied {
    pub screen: Screen,
    pub effects: Box<[Effect]>,
    pub progress: Progress,
}
impl std::fmt::Debug for Applied {
    /// Screen and byte effects have redacted diagnostics; no continuation payload is exposed.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Applied")
            .field("screen", &self.screen)
            .field("effects", &self.effects)
            .field("progress", &self.progress)
            .finish()
    }
}
/// One blocked command records safe structural metadata, never a duplicated command identifier.
#[derive(Clone, Copy)]
struct Wait {
    offset: usize,
    wcc: (u8, u8),
}
/// Owned scratch and output reservations commit together after publication succeeds.
struct Trial {
    frame: Frame,
    message: Option<SavedMessage>,
    ledger: Ledger,
    effects: Effects,
}
/// Already-read WCC operands avoid charging one blocked command twice; Arc clones never duplicate tape bytes.
pub(super) struct Pending {
    pub(super) tape: Arc<[u8]>,
    offset: usize,
    wcc: (u8, u8),
    ledger: Ledger,
}
/// Runner state uses borrowed owners so every nested helper shares one resource history.
struct Run<'a> {
    frame: &'a mut Frame,
    message: &'a mut Option<SavedMessage>,
    ledger: &'a mut Ledger,
    effects: &'a mut Effects,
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
            if command == 0x11 {
                let cc1 = reader.byte(self.ledger)?;
                let cc2 = reader.byte(self.ledger)?;
                if self.message.is_some() {
                    return Ok(Some(Wait {
                        offset: reader.offset(),
                        wcc: (cc1, cc2),
                    }));
                }
                write::wtd(
                    reader,
                    self.frame,
                    self.limits,
                    self.ledger,
                    self.config.ccsid,
                    cc1,
                    cc2,
                )?;
            } else {
                control::command(
                    command,
                    reader,
                    &mut Context {
                        frame: self.frame,
                        message: self.message,
                        config: self.config,
                        limits: self.limits,
                        ledger: self.ledger,
                        effects: self.effects,
                    },
                )?;
            }
        }
        Ok(None)
    }
}
impl DisplayState {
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
        let original = self.owned_bytes()?;
        let mut ledger = Ledger::new(self.limits, original)?;
        ledger.input(record.len())?;
        if let Some(message) = &self.message {
            ledger.set_aux(message.bytes(&self.limits)?);
        }
        let mut frame = self.frame.scratch(&self.limits, &mut ledger)?;
        let mut message = self
            .message
            .as_ref()
            .map(|m| m.scratch(&self.limits, &mut ledger))
            .transpose()?;
        let mut effects = Effects::new();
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
            2 | 5 => true,
            6 | 7 => {
                frame.controls.read_imm = parsed.opcode;
                effects.push(
                    Effect::ReadRequest(if parsed.opcode == 6 {
                        ReadKind::GdsImmediate
                    } else {
                        ReadKind::GdsImmediateAlternate
                    }),
                    &self.limits,
                    &mut ledger,
                )?;
                if parsed.opcode == 7 {
                    frame.controls.read_imm = 0;
                }
                true
            }
            10 => {
                frame.controls.pending_read = 0;
                frame.controls.read_pending = false;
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
        let blocked = if commands {
            frame.controls.keyboard_changed = false;
            frame.controls.pending_cc2 = 0;
            frame.controls.preprocessed = false;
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
                message: &mut message,
                ledger: &mut ledger,
                effects: &mut effects,
                config: self.config,
                limits: &self.limits,
            }
            .commands(&mut reader)?
        } else {
            None
        };
        self.publish(
            Trial {
                frame,
                message,
                ledger,
                effects,
            },
            blocked,
            Some(record),
            None,
        )
    }
    /// A failed acknowledgement never commits a restored row, tape offset or partially consumed counters.
    /// ContinuationFailed is a fatal disposition for the Session caller; it must not retry the same tape.
    pub fn acknowledge_message(&mut self) -> Result<Applied, DisplayError> {
        if self.message.is_none() {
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
        let mut ledger = if let Some(pending) = &self.pending {
            pending.ledger.clone()
        } else {
            let mut ledger = Ledger::new(self.limits, self.owned_bytes()?)?;
            ledger.set_aux(
                self.message
                    .as_ref()
                    .ok_or(DisplayError::NotAwaitingMessage)?
                    .bytes(&self.limits)?,
            );
            ledger
        };
        let mut frame = self.frame.scratch(&self.limits, &mut ledger)?;
        let mut message = self
            .message
            .as_ref()
            .map(|m| m.scratch(&self.limits, &mut ledger))
            .transpose()?;
        let mut effects = Effects::new();
        control::acknowledge(
            &mut frame,
            &mut message,
            &self.limits,
            &mut ledger,
            &mut effects,
        )?;
        let tape = self.pending.as_ref().map(|p| Arc::clone(&p.tape));
        let blocked = if let Some(pending) = &self.pending {
            let mut reader = Reader::new(&pending.tape[pending.offset..], pending.offset);
            write::wtd(
                &mut reader,
                &mut frame,
                &self.limits,
                &mut ledger,
                self.config.ccsid,
                pending.wcc.0,
                pending.wcc.1,
            )?;
            Run {
                frame: &mut frame,
                message: &mut message,
                ledger: &mut ledger,
                effects: &mut effects,
                config: self.config,
                limits: &self.limits,
            }
            .commands(&mut reader)?
        } else {
            None
        };
        if blocked.is_none()
            && let Some(tape) = &tape
        {
            ledger.remove_aux(tape.len())?;
        }
        self.publish(
            Trial {
                frame,
                message,
                ledger,
                effects,
            },
            blocked,
            None,
            tape,
        )
    }
    /// Prefixes do not flush deferred WCC effects or unlock. Complete output is preflighted before state commit.
    fn publish(
        &mut self,
        trial: Trial,
        blocked: Option<Wait>,
        record: Option<&[u8]>,
        tape: Option<Arc<[u8]>>,
    ) -> Result<Applied, DisplayError> {
        let Trial {
            mut frame,
            message,
            mut ledger,
            mut effects,
        } = trial;
        if blocked.is_none() {
            control::finish(&mut frame, &self.limits, &mut ledger, &mut effects)?;
        }
        write::finalize(&mut frame, &mut ledger)?;
        let tape = if blocked.is_some() {
            if let Some(tape) = tape {
                Some(tape)
            } else {
                let record = record.ok_or(DisplayError::InvalidFrame)?;
                ledger.add_aux(record.len(), frame.cells.len(), frame.fields.len())?;
                ledger.reserve(record.len())?;
                ledger
                    .screen
                    .charge(crate::screen::error::ScreenResource::Work, record.len())?;
                Some(Arc::<[u8]>::from(record))
            }
        } else {
            None
        };
        ledger.check_retained(frame.cells.len(), frame.fields.len())?;
        ledger.reserve(size_of::<Applied>() - size_of::<Screen>())?;
        let screen = projection::project(&frame, self.config, &self.limits, &mut ledger)?;
        if blocked.is_none() {
            control::end_of_record(&mut frame);
        }
        let progress = if blocked.is_some() {
            Progress::AwaitingMessageAck
        } else {
            Progress::Complete
        };
        let pending = if let Some(Wait { offset, wcc }) = blocked {
            Some(Pending {
                tape: tape.ok_or(DisplayError::InvalidFrame)?,
                offset,
                wcc,
                ledger,
            })
        } else {
            None
        };
        self.frame = frame;
        self.message = message;
        self.pending = pending;
        Ok(Applied {
            screen,
            effects: effects.into_boxed(),
            progress,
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
mod codepage_tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, limits::DisplayLimits},
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };
    use serde_json::Value;
    /// Actual display normalization is checked across every byte on verified code pages, separately from codec tables.
    #[test]
    fn all_verified_display_bytes_match_numeric_text_and_preserve_native_raw_identity() {
        let data: Value =
            serde_json::from_str(include_str!("../../tests/data/display-bytes.json")).unwrap();
        let mut accepted = 0;
        let mut deferred = 0;
        let mut retained = 0;
        assert_eq!(data["codepages"].as_array().unwrap().len(), 5);
        for cp in data["codepages"].as_array().unwrap() {
            let ccsid = cp["ccsid"].as_u64().unwrap() as u32;
            assert_eq!(cp["rows"].as_array().unwrap().len(), 256);
            for (index, row) in cp["rows"].as_array().unwrap().iter().enumerate() {
                let byte = row[0].as_u64().unwrap() as u8;
                assert_eq!(usize::from(byte), index);
                assert!(row[5].is_null());
                let limits = DisplayLimits::default();
                let mut state = DisplayState::new(
                    DisplayConfig {
                        ccsid,
                        alternate: ScreenSize::Size24x80,
                    },
                    limits,
                )
                .unwrap();
                let result = state.apply_record(
                    &build_record(2, &[4, 17, 0, 0, 16, 0, 1, byte], RecordOptions::default())
                        .unwrap(),
                );
                if matches!(ccsid, 930 | 939 | 1399) && matches!(byte, 14 | 15) {
                    assert!(matches!(
                        result,
                        Err(DisplayError::UnsupportedFeature(
                            UnsupportedFeature::DbcsProjection
                        ))
                    ));
                    deferred += 1;
                    continue;
                }
                let applied =
                    result.unwrap_or_else(|error| panic!("ccsid{ccsid} byte{byte}: {error}"));
                let actual_ch = applied
                    .screen
                    .text(&limits.screen)
                    .unwrap()
                    .chars()
                    .next()
                    .unwrap() as u32;
                if byte == 7 && matches!(ccsid, 930 | 939 | 1399) {
                    assert_eq!(row[2], 32); // Actual PS loses the DEL after its Host0 rewrite and retranslation.
                    assert_eq!(row[4], 127); // Independent CodePage preserves the original raw07 meaning.
                    assert_eq!(actual_ch, 127); // D13 preserves both host07 and DEL, exactly this measured exception.
                } else {
                    assert_eq!(
                        actual_ch,
                        row[2].as_u64().unwrap() as u32,
                        "ccsid{ccsid} byte{byte}"
                    );
                }
                if byte == 7 {
                    assert_eq!(row[1], 32);
                    assert_eq!(state.frame.cells[0].host, 7);
                    retained += 1;
                } else {
                    assert_eq!(
                        u64::from(state.frame.cells[0].host),
                        row[1].as_u64().unwrap()
                    );
                }
                accepted += 1;
            }
        }
        assert_eq!((accepted, deferred, retained), (1274, 6, 5));
    }
}
