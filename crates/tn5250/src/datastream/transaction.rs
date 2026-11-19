//! The existing receive/ack candidates share one actual ownership and allocation boundary (native-display-input D11).
//! Receive, acknowledgement and interactive Sysreq input share concrete Frame/Aux owners without a duplicate text buffer.
use super::{
    DisplayState,
    apply::Applied,
    control::SavedMessage,
    effects::Effects,
    error::DisplayError,
    frame::Frame,
    input::InputStatus,
    limits::{DisplayLimits, Ledger},
    projection,
};
use crate::screen::{error::ScreenResource, model::Screen};

/// DS can share the PS table, share the Sysreq snapshot table, or retain an actually detached table.
#[derive(Default)]
pub(super) enum HostFormat {
    #[default]
    Current,
    Snapshot,
    Detached(super::frame::FormatTable),
}
/// Only actual auxiliary owners live here; error text remains live DS state inside Controls.
#[derive(Default)]
pub(super) struct Aux {
    pub(super) message: Option<SavedMessage>,
    pub(super) sysreq: Option<super::input::sysreq::Snapshot>,
    pub(super) host: HostFormat,
}
impl Aux {
    /// Each separately owned array is counted once; aliases add no fictitious table copies.
    pub(super) fn bytes(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        let mut bytes = 0;
        if let Some(m) = &self.message {
            bytes = limits.checked_add(
                super::error::DisplayResource::RetainedBytes,
                bytes,
                m.bytes(limits)?,
            )?;
        }
        if let Some(s) = &self.sysreq {
            bytes = limits.checked_add(
                super::error::DisplayResource::RetainedBytes,
                bytes,
                s.frame.arrays_bytes(limits)?,
            )?;
        }
        if let HostFormat::Detached(f) = &self.host {
            bytes = limits.checked_add(
                super::error::DisplayResource::RetainedBytes,
                bytes,
                f.bytes(limits)?,
            )?;
        }
        Ok(bytes)
    }
    /// The same cumulative ledger accounts every nested clone before an allocation occurs.
    pub(super) fn scratch(
        &self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        let message = self
            .message
            .as_ref()
            .map(|m| m.scratch(limits, ledger))
            .transpose()?;
        let sysreq = self
            .sysreq
            .as_ref()
            .map(|s| s.scratch(limits, ledger))
            .transpose()?;
        let host = match &self.host {
            HostFormat::Current => HostFormat::Current,
            HostFormat::Snapshot => HostFormat::Snapshot,
            HostFormat::Detached(f) => HostFormat::Detached(f.scratch(limits, ledger)?),
        };
        Ok(Self {
            message,
            sysreq,
            host,
        })
    }
    /// READ borrows the DS-selected format while obtaining all contents from current physical storage.
    pub(super) fn host_fields<'a>(
        &'a self,
        frame: &'a Frame,
    ) -> Result<&'a [super::frame::FrameField], DisplayError> {
        Ok(match &self.host {
            HostFormat::Current => &frame.fields,
            HostFormat::Snapshot => {
                &self
                    .sysreq
                    .as_ref()
                    .ok_or(DisplayError::InvalidFrame)?
                    .frame
                    .fields
            }
            HostFormat::Detached(f) => &f.fields,
        })
    }
    /// SOH flag updates follow DS table identity, even while PS points elsewhere.
    pub(super) fn set_host_cursor_input(
        &mut self,
        frame: &mut Frame,
        value: bool,
    ) -> Result<(), DisplayError> {
        match &mut self.host {
            HostFormat::Current => frame.controls.cursor_move_input = value,
            HostFormat::Snapshot => {
                self.sysreq
                    .as_mut()
                    .ok_or(DisplayError::InvalidFrame)?
                    .frame
                    .controls
                    .cursor_move_input = value
            }
            HostFormat::Detached(f) => f.cursor_move_input = value,
        }
        Ok(())
    }
    /// Every current table declaration is visited without allocating a range cache; removed declarations do not become historical taint.
    pub(super) fn hidden_ranges<'a>(
        &'a self,
        frame: &'a Frame,
        include_inactive: bool,
    ) -> impl Clone + Iterator<Item = std::ops::Range<usize>> + 'a {
        // Fully active current fields already enter Screen's normal declaration mask; only clipped private fields need a second source.
        let current = if include_inactive {
            &frame.fields[..]
        } else {
            &[][..]
        };
        let snapshot = self.sysreq.as_ref().map_or(&[][..], |s| &s.frame.fields);
        let detached = match &self.host {
            HostFormat::Detached(f) => &f.fields[..],
            _ => &[][..],
        };
        [current, snapshot, detached]
            .into_iter()
            .enumerate()
            .flat_map(move |(owner, fields)| {
                fields.iter().map(move |f| {
                    if !f.spec.attribute.non_display()
                        || (owner == 0 && f.spec.start + f.spec.len <= frame.cells.len())
                    {
                        return 0..0;
                    }
                    let start = f.spec.start.min(frame.cells.len());
                    let end = f
                        .spec
                        .start
                        .saturating_add(f.spec.len)
                        .min(frame.cells.len());
                    start..end
                })
            })
    }
    /// Explicit source rebindings release only actual detached ownership, without refunding Working.
    pub(super) fn synchronize(
        &mut self,
        limits: &DisplayLimits,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        if let HostFormat::Detached(f) = &self.host {
            ledger.remove_aux(f.bytes(limits)?)?;
        }
        self.host = HostFormat::Current;
        Ok(())
    }
}
/// Candidate owners are committed together only after all effects and masked publication succeed.
pub(super) struct Transaction {
    pub(super) frame: Frame,
    pub(super) aux: Aux,
    pub(super) ledger: Ledger,
    pub(super) effects: Effects,
    pub(super) partial: Option<Box<[u8]>>,
}
impl Transaction {
    /// Start a new record from actual retained ownership; no pending cumulative counter is silently reset.
    pub(super) fn begin(state: &DisplayState, input_bytes: usize) -> Result<Self, DisplayError> {
        let mut ledger = Ledger::new(state.limits, state.owned_bytes()?)?;
        ledger.input(input_bytes)?;
        ledger.set_aux(state.aux.bytes(&state.limits)?);
        Self::with_ledger(state, ledger)
    }
    /// Ack uses its existing cumulative ledger while cloning all current dynamic candidate owners before mutation.
    pub(super) fn with_ledger(
        state: &DisplayState,
        mut ledger: Ledger,
    ) -> Result<Self, DisplayError> {
        ledger.set_grid(state.frame.grid_bytes());
        let frame = state.frame.scratch(&state.limits, &mut ledger)?;
        let aux = state.aux.scratch(&state.limits, &mut ledger)?;
        let partial = state
            .pending
            .as_ref()
            .and_then(|p| p.partial.as_ref())
            .map(|body| {
                ledger.reserve(body.len())?;
                ledger.screen.charge(ScreenResource::Work, body.len())?;
                Ok::<_, DisplayError>(body.to_vec().into_boxed_slice())
            })
            .transpose()?;
        Ok(Self {
            frame,
            aux,
            ledger,
            effects: Effects::new(),
            partial,
        })
    }
    /// One shared final projection accounts for the exact Applied header and immutable public arrays.
    pub(super) fn project(&mut self, limits: &DisplayLimits) -> Result<Screen, DisplayError> {
        // A grid received during an existing row/Sysreq save cannot be safely restored (grid D6).
        if self.aux.message.is_some() || self.aux.sysreq.is_some() {
            self.frame.require_snapshot_without_grid()?;
        }
        if let Some(snapshot) = &self.aux.sysreq {
            snapshot.frame.require_snapshot_without_grid()?;
        }
        if self.frame.controls.cursor >= self.frame.geometry.len() {
            return Err(DisplayError::InvalidAddress { offset: 0 });
        }
        self.ledger
            .check_retained(self.frame.physical_len(), self.frame.fields.len())?;
        self.ledger
            .reserve(size_of::<Applied>() - size_of::<Screen>())?;
        projection::project(&self.frame, &self.aux, limits, &mut self.ledger)
    }
    /// Read status after the caller's record/input-specific footer, without performing another projection.
    pub(super) fn status(&self) -> InputStatus {
        InputStatus::from_frame(&self.frame, self.aux.sysreq.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{
            DisplayConfig,
            effects::Effect,
            error::{ContinuationFailure, DisplayResource},
        },
        protocol::gds::{RecordOptions, build_record, parse_record},
        screen::limits::ScreenLimits,
        terminal_type::ScreenSize,
    };
    /// Synthetic records use the same public parser/transaction as real callers.
    fn record(body: &[u8]) -> Vec<u8> {
        build_record(2, body, RecordOptions::default()).unwrap()
    }
    /// No test-only public setter or keyboard success stub is required to inspect runtime ownership.
    fn state() -> DisplayState {
        DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap()
    }
    /// Actual SF initializes normal-start master/explicit-exit state through the production path.
    fn modified_exit_field(state: &mut DisplayState, start_zero: bool) {
        let col = if start_zero { 0 } else { 2 };
        state
            .apply_record(&record(&[
                4, 17, 0, 8, 17, 1, col, 29, 0x48, 0x40, 32, 0, 4,
            ]))
            .unwrap();
    }
    /// Save/restore tests move only synthetic native reply bytes; no source objects or host screens are stored.
    fn saved_body(state: &mut DisplayState) -> Vec<u8> {
        let a = state.apply_record(&record(&[4, 2])).unwrap();
        let reply = a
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
        parse_record(reply).unwrap().data.to_vec()
    }
    /// Applied status follows the final EOR unlock and matches the committed no-allocation getter.
    #[test]
    fn applied_status_is_same_point_as_committed_state_and_debug_is_redacted() {
        let mut s = state();
        assert_eq!(s.input_status().cursor, 0);
        assert!(!s.input_status().locked);
        let a = s
            .apply_record(&record(&[4, 17, 32, 8, 193, 194, 195]))
            .unwrap();
        assert_eq!(a.status, s.input_status());
        assert!(!a.status.locked);
        assert!(!a.status.sysreq && !a.status.awaiting_help);
        let debug = format!("{a:?}");
        assert!(!debug.contains("ABC"));
        let before = s.input_status();
        assert!(s.apply_record(&record(&[4, 17, 32])).is_err());
        assert_eq!(s.input_status(), before);
    }
    /// The two source setup routes have equal safe runtime state; native establishes only the currently implemented foundation state.
    #[test]
    fn twenty_numeric_wcc_clear_lifetimes_preserve_field_exited() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/display-input-runtime.json"))
                .unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 20);
        let setup: Vec<u8> = data["initial_record"]["body"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        for row in rows {
            let mut s = state();
            s.apply_record(&record(&setup)).unwrap();
            s.frame.controls.field_exited = true;
            let op = row["operation"].as_u64().unwrap() as u8;
            let body = if op < 8 {
                vec![4, 17, op << 5, 0]
            } else {
                vec![4, if op == 8 { 64 } else { 80 }]
            };
            let a = s.apply_record(&record(&body)).unwrap();
            let after = &row["after"];
            assert_eq!(
                s.frame.controls.master_mdt,
                after["master"].as_bool().unwrap()
            );
            assert_eq!(
                s.frame.controls.field_exited,
                after["field_exited"].as_bool().unwrap()
            );
            assert_eq!(
                s.frame.controls.error_help,
                after["error_help"].as_bool().unwrap()
            );
            assert_eq!(
                u64::from(s.frame.controls.pending_aid),
                after["pending_aid"].as_u64().unwrap()
            );
            assert_eq!(
                s.frame.fields.len(),
                after["fields"].as_u64().unwrap() as usize
            );
            assert_eq!(a.status, s.input_status());
        }
    }
    /// Independent completion state survives exact unmodified SF, empty-table MDT reset and message acknowledgement.
    #[test]
    fn runtime_state_is_not_rederived_from_ffw_or_reset_by_keyboard_helpers() {
        let mut s = state();
        modified_exit_field(&mut s, false);
        assert!(s.frame.controls.master_mdt && s.frame.fields[0].exit_ready);
        s.apply_record(&record(&[4, 17, 0, 0, 17, 1, 2, 29, 0x40, 0, 32, 0, 4]))
            .unwrap();
        assert!(!s.frame.fields[0].spec.ffw.modified());
        assert!(s.frame.fields[0].exit_ready && s.frame.controls.master_mdt);
        s.frame.controls.field_exited = true;
        s.frame.controls.error_help = true;
        s.apply_record(&record(&[4, 80])).unwrap();
        assert!(s.frame.controls.field_exited && s.frame.controls.error_help);
        assert!(!s.frame.controls.master_mdt);
        s.frame.controls.master_mdt = true;
        s.apply_record(&record(&[4, 17, 64, 0])).unwrap();
        assert!(s.frame.controls.master_mdt);
        s.apply_record(&record(&[4, 0x21, 193])).unwrap();
        assert!(!s.frame.controls.error_help);
        s.frame.controls.error_help = true;
        let a = s.acknowledge_message().unwrap();
        assert!(s.frame.controls.field_exited);
        assert!(!a.status.awaiting_help);
        s.frame.controls.error_help = true;
        s.apply_record(&record(&[4, 64])).unwrap();
        assert!(!s.frame.controls.error_help);
        assert!(s.frame.controls.field_exited);
    }
    /// Current-only v2 preserves independent exit-ready/master while unsaved runtime remains current.
    #[test]
    fn saved_v2_flags_roundtrip_and_old_reserved_bits_fail_atomically() {
        let mut s = state();
        modified_exit_field(&mut s, false);
        s.frame.controls.pending_aid = 0xf1;
        let body = saved_body(&mut s);
        assert_eq!(body[2 + 4], 2);
        assert_ne!(body[2 + 31] & 16, 0);
        assert_eq!(body.last().unwrap() & 2, 2);
        s.apply_record(&record(&[4, 64])).unwrap();
        s.frame.controls.field_exited = true;
        s.frame.controls.error_help = true;
        s.apply_record(&record(&body)).unwrap();
        assert!(s.frame.controls.master_mdt && s.frame.fields[0].exit_ready);
        assert_eq!(s.frame.controls.pending_aid, 0xf1);
        assert!(s.frame.controls.field_exited && s.frame.controls.error_help);
        let before = s
            .screen(&ScreenLimits::default())
            .unwrap()
            .text(&ScreenLimits::default())
            .unwrap();
        for (at, value) in [
            (2 + 4, 1),
            (2 + 31, 32),
            (body.len() - 1, 4),
            (body.len() - 1, 3),
        ] {
            let mut bad = body.clone();
            bad[at] = value;
            assert_eq!(
                s.apply_record(&record(&bad)).unwrap_err(),
                DisplayError::InvalidSavedPayload
            );
            assert_eq!(
                s.screen(&ScreenLimits::default())
                    .unwrap()
                    .text(&ScreenLimits::default())
                    .unwrap(),
                before
            );
            assert!(s.frame.controls.master_mdt && s.frame.fields[0].exit_ready);
        }
    }
    /// Automatic SF/restore master excludes start-zero, while explicit saved/current master remains informative.
    #[test]
    fn saved_master_merges_current_saved_and_normal_restored_modified() {
        let mut s = state();
        modified_exit_field(&mut s, true);
        assert!(!s.frame.controls.master_mdt && !s.frame.fields[0].exit_ready);
        let body = saved_body(&mut s);
        s.apply_record(&record(&[4, 64])).unwrap();
        s.apply_record(&record(&body)).unwrap();
        assert!(!s.frame.controls.master_mdt);
        s.frame.controls.master_mdt = true;
        let with_master = saved_body(&mut s);
        s.apply_record(&record(&[4, 64])).unwrap();
        s.apply_record(&record(&with_master)).unwrap();
        assert!(s.frame.controls.master_mdt);
        let mut s = state();
        let clean = saved_body(&mut s);
        s.frame.controls.master_mdt = true;
        s.apply_record(&record(&clean)).unwrap();
        assert!(s.frame.controls.master_mdt);
        let mut s = state();
        modified_exit_field(&mut s, false);
        s.frame.controls.master_mdt = false;
        let normal = saved_body(&mut s);
        s.apply_record(&record(&[4, 64])).unwrap();
        s.apply_record(&record(&normal)).unwrap();
        assert!(s.frame.controls.master_mdt);

        let mut s = state();
        s.apply_record(&record(&[
            4, 17, 0, 8, 17, 1, 2, 29, 0x40, 0, 32, 0, 4, 17, 2, 2, 29, 0x40, 0, 32, 0, 4,
        ]))
        .unwrap();
        let partial = s.apply_record(&record(&[4, 3, 1, 1, 0, 1, 5])).unwrap();
        let bytes = partial
            .effects
            .iter()
            .find_map(|effect| match effect {
                Effect::SendRecord(bytes) => Some(bytes.as_slice()),
                _ => None,
            })
            .unwrap();
        let restore = parse_record(bytes).unwrap().data.to_vec();
        // Until character entry exists, establish the synthetic outside edit directly in its private owner.
        s.frame.cells[82].host = 0xe7;
        s.frame.cells[82].translated = super::super::frame::Translated::Scalar('X');
        s.frame.fields[1].spec.ffw = crate::screen::field::Ffw::new(0x4800);
        s.frame.cells[81].input_mdt = true;
        s.frame.controls.master_mdt = true;
        s.apply_record(&record(&restore)).unwrap();
        assert_eq!(s.frame.cells[82].host, 0xe7);
        assert!(matches!(
            s.frame.cells[82].translated,
            super::super::frame::Translated::Scalar('X')
        ));
        assert!(
            s.frame
                .fields
                .iter()
                .all(|field| !field.spec.ffw.modified())
        );
        assert!(s.frame.controls.master_mdt);
    }
    /// Existing real Cancel replies enforce the new complete-record bound before allocating their fixed bytes.
    #[test]
    fn reply_bytes_zero_exact_overflow_and_fatal_capacity_are_distinct() {
        for (max, ok) in [(0, false), (9, false), (10, true)] {
            let mut s = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: ScreenSize::Size24x80,
                },
                DisplayLimits {
                    max_reply_bytes: max,
                    ..Default::default()
                },
            )
            .unwrap();
            let before = s.input_status();
            let reply = s.apply_record(&build_record(10, &[], RecordOptions::default()).unwrap());
            assert_eq!(reply.is_ok(), ok);
            if !ok {
                assert!(matches!(
                    reply,
                    Err(DisplayError::Limit {
                        resource: DisplayResource::ReplyBytes,
                        ..
                    })
                ));
                assert_eq!(s.input_status(), before);
            }
        }
        let limits = DisplayLimits {
            max_reply_bytes: usize::MAX,
            ..Default::default()
        };
        assert_eq!(limits.limit(DisplayResource::ReplyBytes), 65535);
        assert!(
            limits
                .checked_add(DisplayResource::ReplyBytes, usize::MAX, 1)
                .is_err()
        );
        let save_size = saved_body(&mut state()).len() + 10;
        assert_eq!(save_size, 48 + 1920 * 12 + 12);
        for (max, ok) in [(save_size - 1, false), (save_size, true)] {
            let mut s = state();
            s.limits.max_reply_bytes = max;
            let before = s.input_status();
            let result = s.apply_record(&record(&[4, 2]));
            assert_eq!(result.is_ok(), ok);
            if !ok {
                assert!(matches!(
                    result,
                    Err(DisplayError::Limit {
                        resource: DisplayResource::ReplyBytes,
                        ..
                    })
                ));
                assert_eq!(s.input_status(), before);
            }
        }
        assert_eq!(
            DisplayError::ReplyCapacity.fatal_continuation(),
            DisplayError::ContinuationFailed {
                cause: ContinuationFailure::ReplyCapacity
            }
        );
    }
    /// Shared candidate cloning is resource guarded and does not expose a partially modified owner.
    #[test]
    fn shared_transaction_clone_refuses_one_less_and_preserves_owner() {
        let mut s = state();
        modified_exit_field(&mut s, false);
        let size = s.owned_bytes().unwrap();
        s.limits.max_working_bytes = size * 2 - 1;
        let before = s.input_status();
        assert!(Transaction::begin(&s, 0).is_err());
        assert_eq!(s.input_status(), before);
        assert!(s.frame.controls.master_mdt && s.frame.fields[0].exit_ready);
    }
}
