//! D9/55 owns a fixed set of event definitions. Field-length validation and staging
//! keep an invalid event index from partially replacing an earlier definition (programmable-mouse F1).

use std::time::{Duration, Instant};

use super::{effects::PendingAidId, error::DisplayError, frame::Frame, limits::Ledger};
use crate::screen::{error::ScreenResource as R, grid::GridDirection};

pub(crate) const DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);

/// The first event is the index into the host's fixed table.
pub(super) type Definitions = [Option<Definition>; 19];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Definition {
    pub(super) flags: u8,
    pub(super) second: u8,
    pub(super) aid: u8,
}

impl Definition {
    fn new(flags: u8, second: u8, aid: u8) -> Self {
        Self {
            flags,
            second: if flags & 0x80 != 0 { second } else { 0 },
            aid,
        }
    }

    pub(super) fn paired(self) -> bool {
        self.flags & 0x80 != 0
    }

    pub(super) fn move_cursor(self) -> bool {
        self.flags & 0x40 != 0
    }

    pub(super) fn marker(self) -> bool {
        self.flags & 0x10 != 0
    }

    pub(super) fn queues_while_locked(self) -> bool {
        !self.paired() && self.flags & 0x20 != 0 && self.aid != 0
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pair {
    pub(super) definition: Definition,
    pub(super) first: usize,
    pub(super) previous_cursor: usize,
    pub(super) event: usize,
    pub(super) replace_until: Option<Instant>,
}

/// Timer work captures the accepted gesture and its first position across unrelated screen updates.
#[derive(Clone, Copy)]
pub(super) struct Delayed {
    pub(super) due: Instant,
    pub(super) origin: PendingAidId,
    pub(super) event: usize,
    pub(super) code: u8,
    pub(super) cursor: usize,
    pub(super) first: Option<usize>,
    pub(super) erase_marker: bool,
}

#[derive(Clone, Copy)]
pub(super) struct LockedAid {
    pub(super) code: u8,
    pub(super) origin: PendingAidId,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Mouse {
    pub(super) definitions: Definitions,
    pub(super) pair: Option<Pair>,
    pub(super) locked_aid: Option<LockedAid>,
    pub(super) delayed: Option<Delayed>,
    /// A definition change can leave the marker visible until another operation or Clear Unit (programmable-mouse F6).
    pub(super) marker: Option<usize>,
}

impl Mouse {
    pub(super) fn preflight_marker(
        &self,
        size: usize,
        ledger: &mut Ledger,
    ) -> Result<bool, DisplayError> {
        if let Some(at) = self.marker {
            if at >= size {
                return Err(DisplayError::InvalidFrame);
            }
            ledger.screen.charge(R::Work, 4)?;
        }
        Ok(self.marker.is_some())
    }

    pub(super) fn visit_marker_edges(
        &self,
        size: usize,
        columns: usize,
        mut emit: impl FnMut(usize, GridDirection),
    ) -> Result<(), DisplayError> {
        if let Some(at) = self.marker {
            if at >= size {
                return Err(DisplayError::InvalidFrame);
            }
            for side in [
                GridDirection::Left,
                GridDirection::Top,
                GridDirection::Bottom,
            ] {
                emit(at, side);
            }
            // The next flat cell can be on another row. Draw the real margin in the same row (programmable-mouse F10).
            let right = if (at + 1).is_multiple_of(columns) {
                at
            } else {
                at + 1
            };
            emit(right, GridDirection::Right);
        }
        Ok(())
    }
}

const LENGTH_SENSE: u32 = 0x1005_0110;

pub(super) fn define(
    frame: &mut Frame,
    body: &[u8],
    ledger: &mut Ledger,
) -> Result<Option<u32>, DisplayError> {
    let Some(operands) = body.get(3..) else {
        return Ok(Some(LENGTH_SENSE));
    };
    let (entries, remainder) = operands.as_chunks::<4>();
    if !remainder.is_empty() {
        return Ok(Some(LENGTH_SENSE));
    }
    if entries.is_empty() {
        frame.mouse.definitions = Definitions::default();
        frame.mouse.pair = None;
        return Ok(None);
    }
    ledger.screen.charge(R::Work, entries.len())?;
    let mut candidate = frame.mouse.definitions;
    for &[flags, first, second, aid] in entries {
        let Some(slot) = candidate.get_mut(usize::from(first)) else {
            return Ok(Some(LENGTH_SENSE));
        };
        *slot = Some(Definition::new(flags, second, aid));
    }
    frame.mouse.definitions = candidate;
    frame.mouse.pair = None;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, DisplayState, effects::Effect, limits::DisplayLimits},
        protocol::gds::{RecordOptions, build_record, parse_record},
        terminal_type::ScreenSize,
    };

    pub(super) fn state() -> DisplayState {
        DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size27x132,
            },
            DisplayLimits::default(),
        )
        .unwrap()
    }

    pub(super) fn record(body: &[u8]) -> Vec<u8> {
        build_record(2, body, RecordOptions::default()).unwrap()
    }

    pub(super) fn order(operands: &[u8]) -> Vec<u8> {
        let mut body = vec![4, 0x11, 0, 8, 0x15];
        body.extend(u16::try_from(operands.len() + 4).unwrap().to_be_bytes());
        body.extend([0xd9, 0x55]);
        body.extend(operands);
        record(&body)
    }

    #[test]
    fn host_definitions_merge_and_clear_on_the_measured_commands() {
        let mut s = state();
        s.apply_record(&order(&[
            0xa1, 0xba, 0xcc, 0x4f, 0, 255, 0x31, 0xd0, 18, 255, 0,
        ]))
        .unwrap();
        assert_eq!(
            s.frame.mouse.definitions[0],
            Some(Definition::new(0x4f, 0, 0x31))
        );
        assert_eq!(
            s.frame.mouse.definitions[18],
            Some(Definition::new(0xd0, 255, 0))
        );
        s.apply_record(&order(&[0, 0, 0, 0x40, 0, 0, 0x32, 0, 0, 0, 0x33]))
            .unwrap();
        let installed = s.frame.mouse.definitions;
        assert_eq!(installed[0], Some(Definition::new(0, 0, 0x33)));
        assert_eq!(installed[18], Some(Definition::new(0xd0, 255, 0)));
        s.apply_record(&record(&[
            4, 0x50, 4, 0x11, 0, 0, 0x15, 0, 7, 0xd9, 0x5f, 0, 0, 0,
        ]))
        .unwrap();
        assert_eq!(s.frame.mouse.definitions, installed);
        s.apply_record(&order(&[22, 33, 44])).unwrap();
        assert_eq!(s.frame.mouse.definitions, Definitions::default());
        s.apply_record(&order(&[0, 0, 0, 0x40, 1, 0, 0xf1]))
            .unwrap();
        s.apply_record(&record(&[4, 0x40])).unwrap();
        assert_eq!(s.frame.mouse.definitions, Definitions::default());
    }

    #[test]
    fn malformed_orders_do_not_install_an_earlier_definition() {
        let mut s = state();
        s.apply_record(&order(&[0, 0, 0, 0x40, 1, 0, 0x31]))
            .unwrap();
        let original = s.frame.mouse.definitions;
        for operands in [
            &[0, 0][..],
            &[0, 0, 0, 0][..],
            &[0, 0, 0, 0x40, 1, 0, 0x32, 0x40, 19, 0, 0x33][..],
            &[0, 0, 0, 0x40, 255, 0, 0x32, 0x40, 1, 0, 0x33][..],
        ] {
            let result = s.apply_record(&order(operands)).unwrap();
            let [Effect::SendRecord(response)] = &*result.effects else {
                panic!("invalid definition had no sense response");
            };
            assert_eq!(
                parse_record(response.as_slice()).unwrap().data,
                LENGTH_SENSE.to_be_bytes()
            );
            assert_eq!(s.frame.mouse.definitions, original);
        }
    }
}

#[cfg(test)]
mod timer_tests {
    use super::{tests::*, *};
    use crate::{
        aid_keys::AidKey,
        datastream::{
            DisplayState,
            apply::Applied,
            effects::Effect,
            input::{InputAction, PointerButton, PointerPhase},
        },
        protocol::gds::parse_record,
    };

    fn gesture(
        row: usize,
        column: usize,
        button: PointerButton,
        phase: PointerPhase,
    ) -> InputAction {
        InputAction::Pointer {
            row,
            column,
            button,
            phase,
            shifted: false,
        }
    }

    fn bytes(result: &Applied) -> Vec<u8> {
        let [Effect::SendRecord(record)] = &*result.effects else {
            panic!("expected one 5250 reply");
        };
        parse_record(record.as_slice()).unwrap().data.to_vec()
    }

    fn installed(operands: &[u8]) -> DisplayState {
        let mut state = state();
        state.apply_record(&order(operands)).unwrap();
        state.apply_record(&record(&[4, 0x52, 0, 8])).unwrap();
        state
    }

    #[test]
    fn expiration_requires_due_time_and_lease_and_runs_once() {
        let mut state = installed(&[0, 0, 0, 0x40, 1, 0, 0x31, 0x40, 3, 0, 0x32]);
        let now = Instant::now();
        let action = gesture(4, 9, PointerButton::Left, PointerPhase::Press);
        let prior = state.input_status().cursor;
        let waiting = state.input_at(action, now).unwrap();
        assert!(waiting.applied.effects.is_empty());
        assert!(waiting.queued_aid.is_none());
        assert_eq!(waiting.applied.status.cursor, prior);
        let (due, lease) = state.next_pointer_deadline().unwrap();
        assert_eq!(due, now + DOUBLE_CLICK_INTERVAL);
        assert!(state.expire_pointer(now, lease).unwrap().is_none());

        let later = now + Duration::from_millis(25);
        state.set_pointer_click_interval(Duration::from_millis(55));
        state.input_at(action, later).unwrap();
        let (due2, lease2) = state.next_pointer_deadline().unwrap();
        assert_ne!(lease, lease2);
        assert_eq!(due2, later + Duration::from_millis(55));
        assert!(state.expire_pointer(due2, lease).unwrap().is_none());
        let expired = state.expire_pointer(due2, lease2).unwrap().unwrap();
        assert_eq!(
            expired.aid.queued_record.map(|record| record.id),
            Some(lease2)
        );
        assert_eq!(bytes(&expired), [5, 10, 0x31]);
        assert!(state.expire_pointer(due2, lease2).unwrap().is_none());
    }

    #[test]
    fn timed_pair_keeps_first_position_and_can_be_replaced_only_in_time() {
        let definitions = &[0, 0, 0, 0xd0, 2, 5, 0x31, 0x40, 3, 0, 0x32];
        let first = gesture(4, 9, PointerButton::Left, PointerPhase::Click);
        let second = gesture(5, 11, PointerButton::Right, PointerPhase::Click);
        let double = gesture(5, 11, PointerButton::Left, PointerPhase::DoubleClick);
        let now = Instant::now();

        let mut state = installed(definitions);
        state.input_at(first, now).unwrap();
        assert_eq!(
            bytes(
                &state
                    .input_at(double, now + DOUBLE_CLICK_INTERVAL)
                    .unwrap()
                    .applied
            ),
            [6, 12, 0x32]
        );
        assert!(state.next_pointer_deadline().is_none());

        let mut state = installed(definitions);
        state.input_at(first, now).unwrap();
        let late = now + DOUBLE_CLICK_INTERVAL + Duration::from_millis(1);
        assert!(
            state
                .input_at(double, late)
                .unwrap()
                .applied
                .effects
                .is_empty()
        );
        assert!(state.next_pointer_deadline().is_none());
        assert!(
            state
                .input_at(second, late)
                .unwrap()
                .applied
                .effects
                .is_empty()
        );
        let (due, lease) = state.next_pointer_deadline().unwrap();
        assert_eq!(due, late + DOUBLE_CLICK_INTERVAL);
        let reply = state.expire_pointer(due, lease).unwrap().unwrap();
        assert_eq!(bytes(&reply), [6, 12, 0x80, 5, 10, 0x31]);
        assert!(state.frame.mouse.marker.is_none());
    }

    #[test]
    fn a_gesture_accepted_before_a_host_lock_finishes_with_its_read() {
        let mut state = installed(&[0, 0, 0, 0x40, 1, 0, 0x31, 0x40, 3, 0, 0x32]);
        let now = Instant::now();
        state
            .input_at(gesture(4, 9, PointerButton::Left, PointerPhase::Press), now)
            .unwrap();
        let (due, lease) = state.next_pointer_deadline().unwrap();
        let locked = state.apply_record(&record(&[4, 0x11, 0x20, 0])).unwrap();
        assert!(locked.status.locked);
        assert!(locked.effects.is_empty());
        let expired = state.expire_pointer(due, lease).unwrap().unwrap();
        assert_eq!(bytes(&expired), [5, 10, 0x31]);
        assert!(expired.status.locked);
    }

    #[test]
    fn an_accepted_timer_survives_definition_clear_and_yields_to_a_new_aid() {
        let definitions = &[
            0, 0, 0, 0x40, 1, 0, 0x31, 0x40, 3, 0, 0x32, 0x40, 5, 0, 0x33,
        ];
        let press = gesture(4, 9, PointerButton::Left, PointerPhase::Press);
        let other = gesture(5, 11, PointerButton::Right, PointerPhase::Click);
        let now = Instant::now();

        let mut state = installed(definitions);
        state.input_at(press, now).unwrap();
        let (due, lease) = state.next_pointer_deadline().unwrap();
        state.apply_record(&order(&[0, 0, 0])).unwrap();
        assert_eq!(
            bytes(&state.expire_pointer(due, lease).unwrap().unwrap()),
            [5, 10, 0x31]
        );

        let mut state = installed(definitions);
        state.input_at(press, now).unwrap();
        let (due, lease) = state.next_pointer_deadline().unwrap();
        assert_eq!(
            bytes(&state.input_at(other, now).unwrap().applied),
            [6, 12, 0x33]
        );
        assert!(state.expire_pointer(due, lease).unwrap().is_none());

        for change in [InputAction::Aid(AidKey::SysReq), other] {
            let mut state = installed(definitions);
            state.input_at(press, now).unwrap();
            let (due, lease) = state.next_pointer_deadline().unwrap();
            if change == other {
                state.apply_record(&record(&[4, 0x40])).unwrap();
            } else {
                state.input_at(change, now).unwrap();
            }
            assert!(state.expire_pointer(due, lease).unwrap().is_none());
        }
    }
}
