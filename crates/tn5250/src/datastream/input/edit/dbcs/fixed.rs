//! Only, Pure, and Either share the ordinary DBCS character gates. Bulk edits
//! address the usable parts of each member, keeping structural SO/SI slots in place.

use super::{Buffer, Outcome, glyph_span, null_cell, put_prepared, reject};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource as D},
        frame::{DbcsRole, Frame, FrameField},
        input::{
            character::{self, Candidate},
            edit::continued::{Chain, Segment, carry_cell},
        },
        limits::Ledger,
    },
    screen::{error::ScreenResource as R, field::DbcsType},
};
use std::ops::Range;

/// Active Either and Only reserve the physically separate shift guard slots.
fn guarded(field: &FrameField) -> bool {
    field.spec.dbcs == DbcsType::Only
        || (field.spec.dbcs == DbcsType::Either && field.either_active)
}

struct Areas {
    positions: Vec<usize>,
    current: Range<usize>,
}

/// An edit operates on payload slots only; each marker and each unused intervening column stays physical.
fn areas(frame: &Frame, chain: &Chain, ledger: &mut Ledger) -> Result<Areas, DisplayError> {
    let limits = ledger.limits();
    ledger.reserve(limits.checked_product(D::WorkingBytes, chain.width, size_of::<usize>())?)?;
    let mut positions = Vec::with_capacity(chain.width);
    let mut current = 0..0;
    for (index, segment) in chain.segments.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        let shift = usize::from(guarded(&frame.fields[segment.id]));
        let span = segment.logical();
        if shift * 2 >= span.len() {
            return Err(DisplayError::InvalidFrame);
        }
        let start = positions.len();
        let payload = span.start + shift..span.end - shift;
        ledger.screen.charge(R::Work, payload.len())?;
        positions.extend(payload);
        if index == chain.current {
            current = start..positions.len();
        }
    }
    Ok(Areas { positions, current })
}

/// Reject a moved pair that would end across an intervening guard slot or a different mode.
fn complete_pairs(
    frame: &Frame,
    chain: &Chain,
    buffer: &Buffer,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    for segment in &chain.segments {
        let field = &frame.fields[segment.id];
        let span = segment.logical();
        ledger.screen.charge(R::Work, span.len())?;
        let dbcs = guarded(field) || field.spec.dbcs == DbcsType::Pure;
        let mut pair = false;
        for cell in &buffer.cells[span] {
            if pair {
                if cell.dbcs != DbcsRole::Trail {
                    return Ok(false);
                }
                pair = false;
            } else if cell.dbcs == DbcsRole::Lead {
                if !dbcs {
                    return Ok(false);
                }
                pair = true;
            } else if cell.dbcs == DbcsRole::Trail {
                return Ok(false);
            }
        }
        if pair {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Reservation precedes encoding. Moving across members may change neither guard slots nor glyph integrity.
pub(in crate::datastream::input::edit) fn insert(
    frame: &mut Frame,
    id: usize,
    value: Candidate,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let chain = Chain::new(frame, id, ledger)?;
    let segment = &chain.segments[chain.current];
    let original = frame.controls.cursor;
    let glyph = glyph_span(frame, original, ledger)?;
    if glyph.start < segment.physical.start {
        return Ok(reject(101));
    }
    let at = segment.base + glyph.start - segment.physical.start;
    let payload = |segment: &Segment| {
        let shift = usize::from(guarded(&frame.fields[segment.id]));
        let span = segment.logical();
        span.start + shift..span.end - shift
    };
    let slots = payload(segment);
    let width = value.columns.count();
    if at < slots.start || at + width > slots.end {
        return Ok(reject(18));
    }
    let mut buffer = chain.buffer(frame, ledger)?;
    if !chain.insert(&mut buffer, (glyph.start, at), width, payload, ledger)? {
        return Ok(reject(18));
    }
    let prepared = match character::encode(value, ledger) {
        Ok(prepared) => prepared,
        Err(DisplayError::Encoding) => return Ok(Outcome::Encoding),
        Err(error) => return Err(error),
    };
    put_prepared(&mut buffer, at, prepared, ledger)?;
    if !complete_pairs(frame, &chain, &buffer, ledger)? {
        return Ok(reject(18));
    }
    let boundary = at + width == slots.end;
    let next = chain.segments.get(chain.current + 1);
    let ffw = frame.fields[segment.id].spec.ffw;
    let cursor = if boundary {
        next.map_or(segment.physical.end - 1, |next| next.physical.start)
    } else {
        glyph.start + width
    };
    let complete = boundary && next.is_none() && (ffw.auto_enter() || ffw.requires_exit());
    chain.commit(frame, buffer, cursor, complete, ledger)
}

/// A physical deletion holds each structural delimiter in place and compacts the remaining logical payload.
pub(in crate::datastream::input::edit) fn delete(
    frame: &mut Frame,
    id: usize,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let chain = Chain::new(frame, id, ledger)?;
    let segment = &chain.segments[chain.current];
    let span = glyph_span(frame, position, ledger)?;
    let width = span.end - span.start;
    if span.start < segment.physical.start
        || span.end > segment.physical.end
        || matches!(
            frame.cells[position].dbcs,
            DbcsRole::ShiftOut | DbcsRole::ShiftIn
        )
    {
        return Ok(reject(101));
    }
    let at = segment.base + span.start - segment.physical.start;
    let data = areas(frame, &chain, ledger)?;
    let Some(caret) = data.current.clone().find(|&i| data.positions[i] == at) else {
        return Ok(reject(101));
    };
    if caret + width > data.current.end {
        return Ok(reject(101));
    }
    let end = data.positions.len();
    let mut buffer = chain.buffer(frame, ledger)?;
    ledger.screen.charge(R::Work, end - caret)?;
    for index in caret..end - width {
        carry_cell(
            &mut buffer,
            data.positions[index + width],
            data.positions[index],
        );
    }
    for &slot in &data.positions[end - width..] {
        let role = buffer.cells[slot].dbcs;
        buffer.cells[slot] = null_cell(buffer.cells[slot]);
        if matches!(role, DbcsRole::Lead | DbcsRole::Trail) {
            buffer.cells[slot].dbcs = role;
        }
    }
    if !complete_pairs(frame, &chain, &buffer, ledger)? {
        return Ok(reject(101));
    }
    chain.commit(frame, buffer, span.start, false, ledger)
}

#[cfg(test)]
mod tests {
    use crate::{
        datastream::{
            DisplayConfig, DisplayState,
            input::{
                InputAction, InputKey,
                edit::{Outcome, delete},
                navigation,
            },
            limits::{DisplayLimits, Ledger},
        },
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };

    const FIRST: usize = 329;
    const MIDDLE: usize = 489;
    const LAST: usize = 649;

    fn fixture(fcw: u8, flag: u8, reversed: bool) -> DisplayState {
        let shifted = fcw != 0x20;
        let first = if shifted {
            &[0x0e, 0x44, 0x82, 0x44, 0x84, 0x44, 0x85, 0x0f]
        } else {
            &[0x44, 0x82, 0x44, 0x84, 0x44, 0x85, 0x44, 0x86]
        };
        let middle = if shifted {
            &[0x0e, 0x44, 0x87, 0x44, 0x88, 0, 0, 0x0f]
        } else {
            &[0x44, 0x87, 0x44, 0x88, 0, 0, 0, 0]
        };
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let mut body = vec![4, 0x11, 0, 8];
        let (middle_row, last_row, tail) = if reversed {
            let payload: &[u8] = if shifted {
                &[14, 0x44, 0x89, 0x44, 0x8a, 0, 0, 15]
            } else {
                &[0x44, 0x89, 0x44, 0x8a, 0, 0, 0, 0]
            };
            (9, 7, payload)
        } else {
            (7, 9, &[][..])
        };
        for (row, role, payload) in [
            (5, 1, &first[..]),
            (6, 0, &[0xc4, 0xc5]),
            (middle_row, 3, &middle[..]),
            (last_row, 2, tail),
        ] {
            body.extend_from_slice(&[0x11, row, 9, 0x1d, 0x40, if role == 1 { flag } else { 0 }]);
            if role == 1 {
                body.extend_from_slice(&[0x82, fcw]);
            }
            if role != 0 {
                body.extend_from_slice(&[0x86, role]);
            }
            body.extend_from_slice(&[0x20, 0, 8, 0x10, 0, payload.len() as u8]);
            body.extend_from_slice(payload);
        }
        state
            .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        state
    }

    fn type_key(state: &mut DisplayState, cursor: usize, ch: char, insert: bool) -> Outcome {
        state.frame.controls.cursor = cursor;
        state.frame.controls.insert_mode = insert;
        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        navigation::character(&mut state.frame, ch, 939, &state.limits, &mut ledger).unwrap()
    }

    fn bytes(state: &DisplayState, at: usize) -> Vec<u8> {
        state.frame.cells[at..at + 8]
            .iter()
            .map(|cell| cell.host)
            .collect()
    }

    #[test]
    fn only_chain_moves_complete_pairs_and_keeps_guard_slots() {
        let mut state = fixture(0, 0, false);
        assert!(matches!(
            type_key(&mut state, FIRST + 5, '一', true),
            Outcome::Accepted { .. }
        ));
        assert_eq!(state.frame.controls.cursor, MIDDLE);
        assert_eq!(
            bytes(&state, FIRST),
            [14, 0x44, 0x82, 0x44, 0x84, 0x45, 0x41, 15]
        );
        assert_eq!(
            bytes(&state, MIDDLE),
            [14, 0x44, 0x85, 0x44, 0x87, 0x44, 0x88, 15]
        );
        assert_eq!(state.frame.cells[LAST].host, 14);
        assert_eq!(state.frame.cells[LAST + 7].host, 15);

        let mut state = fixture(0, 0, false);
        state.frame.controls.cursor = FIRST + 1;
        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        let result = delete(&mut state.frame, false, &state.limits, &mut ledger).unwrap();
        assert!(matches!(result, Outcome::Accepted { .. }));
        assert_eq!(
            bytes(&state, FIRST),
            [14, 0x44, 0x84, 0x44, 0x85, 0x44, 0x87, 15]
        );
        assert_eq!(bytes(&state, MIDDLE), [14, 0x44, 0x88, 0, 0, 0, 0, 15]);
        let mut auto = fixture(0, 0x80, false);
        assert_eq!(
            type_key(&mut auto, LAST + 5, '一', false),
            Outcome::Aid(crate::aid_keys::AidKey::Enter)
        );
        assert_eq!(auto.frame.controls.cursor, LAST + 7);
        let mut exit = fixture(0, 0x40, false);
        assert!(matches!(
            type_key(&mut exit, LAST + 5, '一', false),
            Outcome::Accepted { completion: None }
        ));
        assert_eq!(exit.frame.controls.cursor, LAST + 5);
        assert!(exit.frame.controls.field_exited);
    }

    #[test]
    fn pure_and_either_continued_gates_keep_the_active_segment_mode() {
        let mut pure = fixture(0x20, 0, false);
        assert!(matches!(
            type_key(&mut pure, FIRST, '一', true),
            Outcome::Accepted { .. }
        ));
        assert_eq!(
            bytes(&pure, FIRST),
            [0x45, 0x41, 0x44, 0x82, 0x44, 0x84, 0x44, 0x85]
        );
        assert_eq!(
            bytes(&pure, MIDDLE),
            [0x44, 0x86, 0x44, 0x87, 0x44, 0x88, 0, 0]
        );
        assert_eq!(
            type_key(&mut pure, FIRST + 2, 'Q', false),
            Outcome::Operator {
                code: 96,
                cursor: None
            }
        );

        let mut either = fixture(0x40, 0, false);
        assert!(matches!(
            type_key(&mut either, FIRST + 1, 'Q', false),
            Outcome::Accepted { .. }
        ));
        assert_eq!(either.frame.controls.cursor, FIRST + 1);
        assert_eq!(bytes(&either, FIRST), [0xd8, 0, 0, 0, 0, 0, 0, 0]);
        assert!(!either.frame.fields[0].either_active);
        assert!(either.frame.fields[2].either_active);
        assert!(matches!(
            type_key(&mut either, LAST, '一', false),
            Outcome::Accepted { .. }
        ));
        assert_eq!(bytes(&either, LAST), [14, 0x45, 0x41, 15, 0, 0, 0, 0]);
        assert_eq!(either.frame.controls.cursor, LAST + 3);
    }
    #[test]
    fn fixed_insertion_with_backward_sba_protects_the_displaced_pair() {
        let mut state = fixture(0, 0, true);
        let original_middle = bytes(&state, LAST);
        let original_tail = bytes(&state, MIDDLE);
        assert_eq!(
            type_key(&mut state, LAST + 1, '一', true),
            Outcome::Operator {
                code: 18,
                cursor: None
            }
        );
        assert_eq!(bytes(&state, LAST), original_middle);
        assert_eq!(bytes(&state, MIDDLE), original_tail);
        assert!(!state.frame.controls.master_mdt);

        assert!(matches!(
            type_key(&mut state, FIRST + 5, '一', true),
            Outcome::Accepted { .. }
        ));
        assert_eq!(state.frame.controls.cursor, LAST);
        assert_eq!(
            bytes(&state, LAST),
            [14, 0x44, 0x85, 0x44, 0x87, 0x44, 0x88, 15]
        );
        assert_eq!(
            bytes(&state, MIDDLE),
            [14, 0, 0, 0x44, 0x89, 0x44, 0x8a, 15]
        );
    }

    #[test]
    fn only_control_pairs_preserve_guards_and_follow_explicit_completion() {
        for key in [navigation::Key::Dup, navigation::Key::FieldMark] {
            let mut state = fixture(0, 0, false);
            state
                .apply_record(
                    &build_record(
                        2,
                        &[
                            4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x50, 0, 0x20, 0, 8, 0x11, 10, 9,
                            0x1d, 0x40, 0, 0x20, 0, 2,
                        ],
                        RecordOptions::default(),
                    )
                    .unwrap(),
                )
                .unwrap();
            let before = bytes(&state, FIRST);
            state.frame.controls.cursor = if key == navigation::Key::Dup {
                FIRST + 3
            } else {
                FIRST + 7
            };
            let mut ledger = Ledger::new(state.limits, 0).unwrap();
            assert!(matches!(
                navigation::key(&mut state.frame, key, 939, &state.limits, &mut ledger).unwrap(),
                Outcome::Accepted { .. }
            ));
            if key == navigation::Key::Dup {
                assert_eq!(
                    bytes(&state, FIRST),
                    [14, 0x44, 0x82, 0x1c, 0x1c, 0x1c, 0x1c, 15]
                );
                assert_eq!(
                    bytes(&state, MIDDLE),
                    [14, 0x44, 0x87, 0x44, 0x88, 0, 0, 15]
                );
                assert_eq!(state.frame.controls.cursor, FIRST + 80);
            } else {
                assert_eq!(bytes(&state, FIRST), before);
                assert_eq!(
                    bytes(&state, MIDDLE),
                    [14, 0x1e, 0x1e, 0x44, 0x88, 0, 0, 15]
                );
                assert_eq!(state.frame.controls.cursor, LAST + 80);
            }
        }
    }

    #[test]
    fn erase_input_accepts_an_either_suffix_with_an_interior_shift_in() {
        let mut state = fixture(0x40, 0, false);
        assert!(matches!(
            type_key(&mut state, LAST, '一', false),
            Outcome::Accepted { .. }
        ));
        state.frame.controls.home = FIRST;
        state.frame.controls.keyboard_locked = false;
        state.input(InputAction::Key(InputKey::EraseInput)).unwrap();
        assert_eq!(bytes(&state, FIRST), [14, 0, 0, 0, 0, 0, 0, 15]);
        assert_eq!(bytes(&state, MIDDLE), [14, 0, 0, 0, 0, 0, 0, 15]);
        assert_eq!(bytes(&state, LAST), [14, 0, 0, 15, 0, 0, 0, 0]);
        assert_eq!(state.frame.controls.cursor, FIRST + 1);
    }
}
