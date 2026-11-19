//! D9/55 owns a fixed set of event definitions. Field-length validation and staging
//! keep an invalid event index from partially replacing an earlier definition (programmable-mouse F1).

use super::{error::DisplayError, frame::Frame, limits::Ledger};
use crate::screen::error::ScreenResource as R;

/// The first-event index is implicit. The contents are flags, second event and AID.
pub(super) type Definitions = [Option<[u8; 3]>; 19];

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
        frame.mouse_definitions = Definitions::default();
        return Ok(None);
    }
    ledger.screen.charge(R::Work, entries.len())?;
    let mut candidate = frame.mouse_definitions;
    for &[flags, first, second, aid] in entries {
        let Some(slot) = candidate.get_mut(usize::from(first)) else {
            return Ok(Some(LENGTH_SENSE));
        };
        let second = if flags & 0x80 != 0 { second } else { 0 };
        *slot = Some([flags, second, aid]);
    }
    frame.mouse_definitions = candidate;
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
        assert_eq!(s.frame.mouse_definitions[0], Some([0x4f, 0, 0x31]));
        assert_eq!(s.frame.mouse_definitions[18], Some([0xd0, 255, 0]));
        s.apply_record(&order(&[0, 0, 0, 0x40, 0, 0, 0x32, 0, 0, 0, 0x33]))
            .unwrap();
        let installed = s.frame.mouse_definitions;
        assert_eq!(installed[0], Some([0, 0, 0x33]));
        assert_eq!(installed[18], Some([0xd0, 255, 0]));
        s.apply_record(&record(&[
            4, 0x50, 4, 0x11, 0, 0, 0x15, 0, 7, 0xd9, 0x5f, 0, 0, 0,
        ]))
        .unwrap();
        assert_eq!(s.frame.mouse_definitions, installed);
        s.apply_record(&order(&[22, 33, 44])).unwrap();
        assert_eq!(s.frame.mouse_definitions, Definitions::default());
        s.apply_record(&order(&[0, 0, 0, 0x40, 1, 0, 0xf1]))
            .unwrap();
        s.apply_record(&record(&[4, 0x40])).unwrap();
        assert_eq!(s.frame.mouse_definitions, Definitions::default());
    }

    #[test]
    fn malformed_orders_do_not_install_an_earlier_definition() {
        let mut s = state();
        s.apply_record(&order(&[0, 0, 0, 0x40, 1, 0, 0x31]))
            .unwrap();
        let original = s.frame.mouse_definitions;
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
            assert_eq!(s.frame.mouse_definitions, original);
        }
    }
}
