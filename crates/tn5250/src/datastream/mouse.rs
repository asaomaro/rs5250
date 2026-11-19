//! D9/55 owns a fixed set of event definitions. Field-length validation and staging
//! keep an invalid event index from partially replacing an earlier definition (programmable-mouse F1).

use super::{effects::PendingAidId, error::DisplayError, frame::Frame, limits::Ledger};
use crate::screen::{
    error::ScreenResource as R,
    grid::{GridCell, GridDirection},
};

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

    pub(super) fn project_marker(
        &self,
        cells: &mut [GridCell],
        columns: usize,
    ) -> Result<(), DisplayError> {
        if let Some(at) = self.marker {
            let cell = cells.get_mut(at).ok_or(DisplayError::InvalidFrame)?;
            for side in [
                GridDirection::Left,
                GridDirection::Top,
                GridDirection::Bottom,
            ] {
                cell.add_button_edge(side);
            }
            // The next flat cell can be on another row. Draw the real margin in the same row (programmable-mouse F10).
            let right = if (at + 1).is_multiple_of(columns) {
                at
            } else {
                at + 1
            };
            cells[right].add_button_edge(GridDirection::Right);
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

    fn state() -> DisplayState {
        DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size27x132,
            },
            DisplayLimits::default(),
        )
        .unwrap()
    }

    fn record(body: &[u8]) -> Vec<u8> {
        build_record(2, body, RecordOptions::default()).unwrap()
    }

    fn order(operands: &[u8]) -> Vec<u8> {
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
