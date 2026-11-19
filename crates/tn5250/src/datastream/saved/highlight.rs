//! The extension retains FCW 0x89 and the active field's entry coordinate (screen-controls D4).

use super::{Cursor, Emit, FIELD, Frame, FrameField, INVALID, field_read};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource as D},
        highlight::{Focus, Highlight, focused_field},
        limits::{DisplayLimits, Ledger},
    },
    screen::{error::ScreenResource as R, field::ContinuedSegment, geometry::Geometry},
};

pub(super) const FLAG: u16 = 0x2000;
const HEADER: usize = 6;
const ENTRY: usize = 3;
const ABSENT: u16 = u16::MAX;

#[derive(Default)]
pub(super) struct Plan<'a> {
    entries: &'a [[u8; ENTRY]],
    pub(super) focus: Option<Focus>,
}

impl<'a> Plan<'a> {
    pub(super) fn parse(
        reader: &mut Cursor<'a>,
        flags: u16,
        fields: &[u8],
        geometry: Geometry,
        bound: usize,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        if flags & FLAG == 0 {
            return Ok(Self::default());
        }
        let count = usize::from(reader.word()?);
        let (fields, _) = fields.as_chunks::<FIELD>();
        if count == 0 || count > fields.len() {
            return Err(INVALID);
        }
        let (entries, _) = reader.bytes(count * ENTRY)?.as_chunks::<ENTRY>();
        let active = reader.word()?;
        let anchor = reader.word()?;
        if (active == ABSENT) != (anchor == ABSENT) {
            return Err(INVALID);
        }
        ledger.screen.charge(R::Work, count * FIELD)?;
        let mut previous = None;
        let mut focus = None;
        for &[hi, lo, operand] in entries {
            let ordinal = u16::from_be_bytes([hi, lo]);
            if previous.is_some_and(|prior| prior >= ordinal) || operand & 0xc0 != 0 {
                return Err(INVALID);
            }
            let index = usize::from(ordinal);
            let field = read(fields.get(index).ok_or(INVALID)?, bound)?;
            let highlight = Highlight::from_operand(operand)?;
            if !highlight.valid_for(field.spec) {
                return Err(INVALID);
            }
            if active != ABSENT && active == ordinal {
                let anchor = usize::from(anchor);
                if anchor >= geometry.len()
                    || (highlight.hides_cursor() && field.spec.start >= geometry.len())
                    || !includes_anchor(fields, index, field, anchor, highlight, bound, ledger)?
                {
                    return Err(INVALID);
                }
                focus = Some(Focus {
                    field_start: field.spec.start,
                    anchor,
                    hide_cursor: highlight.hides_cursor(),
                });
            }
            previous = Some(ordinal);
        }
        if (active != ABSENT) != focus.is_some() {
            return Err(INVALID);
        }
        Ok(Self { entries, focus })
    }

    pub(super) fn decode_fields(
        &self,
        fields: &mut [FrameField],
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        ledger.screen.charge(R::Work, self.entries.len())?;
        for &[hi, lo, operand] in self.entries {
            fields[usize::from(u16::from_be_bytes([hi, lo]))].highlight =
                Some(Highlight::from_operand(operand)?);
        }
        Ok(())
    }
}

fn read(bytes: &[u8; FIELD], bound: usize) -> Result<FrameField, DisplayError> {
    field_read(&mut Cursor { bytes, at: 0 }, bound)
}

fn includes_anchor(
    fields: &[[u8; FIELD]],
    index: usize,
    head: FrameField,
    anchor: usize,
    highlight: Highlight,
    bound: usize,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    let contains = |field: FrameField| {
        let start = field.spec.start;
        let end = start + field.spec.len;
        // An adjacent empty cell can be the genuine entry column of a hidden I/O field (F14).
        (start..end).contains(&anchor)
            || (highlight.hides_cursor() && (anchor + 1 == start || anchor == end))
    };
    let in_head = contains(head);
    if in_head || head.spec.continued == ContinuedSegment::None {
        return Ok(in_head);
    }
    for bytes in &fields[index + 1..] {
        ledger.screen.charge(R::Work, FIELD)?;
        let field = read(bytes, bound)?;
        match field.spec.continued {
            ContinuedSegment::None => continue,
            ContinuedSegment::First => break,
            ContinuedSegment::Middle if contains(field) => return Ok(true),
            ContinuedSegment::Middle => {}
            ContinuedSegment::Last => return Ok(contains(field)),
        }
    }
    Ok(false)
}

pub(super) struct Encoding {
    count: usize,
    focus: Option<(usize, usize)>,
}

impl Encoding {
    pub(super) fn prepare(frame: &Frame, ledger: &mut Ledger) -> Result<Self, DisplayError> {
        ledger.screen.charge(R::Work, frame.fields.len())?;
        let count = frame
            .fields
            .iter()
            .filter(|field| {
                field
                    .highlight
                    .is_some_and(|highlight| highlight.valid_for(field.spec))
            })
            .count();
        let focus = if let Some(focus) = frame.controls.highlight_focus {
            let head = focused_field(frame, ledger)?.ok_or(INVALID)?;
            if focus.anchor >= frame.geometry.len() {
                return Err(INVALID);
            }
            Some((head, focus.anchor))
        } else {
            None
        };
        Ok(Self { count, focus })
    }

    pub(super) fn size(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        if self.count == 0 {
            return Ok(0);
        }
        let fields = limits.checked_product(D::SavedBytes, self.count, ENTRY)?;
        limits.checked_add(D::SavedBytes, HEADER, fields)
    }

    pub(super) fn emit(&self, frame: &Frame, writer: &mut Emit) -> Result<(), DisplayError> {
        writer.word(self.count)?;
        for (index, field) in frame.fields.iter().enumerate() {
            if let Some(highlight) = field
                .highlight
                .filter(|highlight| highlight.valid_for(field.spec))
            {
                writer.word(index)?;
                writer.byte(highlight.operand())?;
            }
        }
        let absent = usize::from(ABSENT);
        let (head, anchor) = self.focus.unwrap_or((absent, absent));
        writer.word(head)?;
        writer.word(anchor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        aid_keys::AidKey,
        datastream::{
            DisplayConfig, DisplayState,
            apply::Applied,
            effects::Effect,
            input::{InputAction, InputKey},
        },
        protocol::gds::{RecordOptions, build_record, parse_record},
        terminal_type::ScreenSize,
    };

    fn state(wide: bool) -> DisplayState {
        let config = DisplayConfig {
            ccsid: if wide { 939 } else { 37 },
            alternate: if wide {
                ScreenSize::Size27x132
            } else {
                ScreenSize::Size24x80
            },
        };
        let mut display = DisplayState::new(config, DisplayLimits::default()).unwrap();
        if wide {
            apply(&mut display, &[4, 0x20, 0]);
        }
        display
    }

    fn record(body: &[u8]) -> Vec<u8> {
        build_record(2, body, RecordOptions::default()).unwrap()
    }

    fn apply(state: &mut DisplayState, body: &[u8]) -> Applied {
        state.apply_record(&record(body)).unwrap()
    }

    fn packet(applied: &Applied) -> &[u8] {
        let [Effect::SendRecord(record)] = applied.effects.as_ref() else {
            panic!("expected exactly one logical reply");
        };
        parse_record(record.as_slice()).unwrap().data
    }

    fn focus_io(state: &mut DisplayState) {
        apply(
            state,
            &[
                4, 0x11, 0, 8, 0x11, 2, 8, 0x1d, 0x46, 0, 0x89, 0x2d, 0x20, 0, 4, 0xc1, 0xc2, 0xc3,
                0xc4, 0x11, 3, 8, 0x1d, 0x48, 0, 0x89, 0x0e, 0x20, 0, 4, 0x15, 0, 11, 0xd9, 0x55,
                0, 0, 0, 0x40, 5, 0, 0x32, 0x13, 1, 10,
            ],
        );
        state
            .input(InputAction::MoveTo { row: 1, column: 10 })
            .unwrap();
        assert!(!state.input_status().cursor_visible);
    }

    #[test]
    fn full_and_partial_network_saves_keep_the_actual_io_entry_column() {
        for wide in [false, true] {
            let mut source = state(wide);
            focus_io(&mut source);
            let cols = source.frame.geometry.cols();
            for (command, header) in [(&[4, 2][..], 2), (&[4, 3, 2, 1, 0, 2, 18][..], 8)] {
                let saved = apply(&mut source, command);
                let body = packet(&saved);
                let flags = u16::from_be_bytes([body[header + 30], body[header + 31]]);
                assert_eq!(
                    flags & (FLAG | super::super::mouse::FLAG),
                    FLAG | super::super::mouse::FLAG
                );
                let mut target = state(wide);
                let restored = apply(&mut target, body);
                assert!(!restored.status.cursor_visible);
                assert_eq!(restored.status.cursor, cols + 8);
                let pressed = target
                    .input(InputAction::Key(InputKey::Down))
                    .unwrap()
                    .applied;
                assert!(pressed.status.cursor_visible);
                assert_eq!(pressed.status.cursor, 2 * cols + 10);
                let reported = apply(&mut target, &[4, 0x62]);
                assert_eq!(packet(&reported)[cols + 7], 0x20);
                assert_eq!(packet(&reported)[2 * cols + 7], 0x2e);
            }
        }
    }

    #[test]
    fn io_adjacent_entry_survives_network_restores() {
        for wide in [false, true] {
            for host_cursor in [false, true] {
                for column in [7u8, 12] {
                    let mut source = state(wide);
                    let cols = source.frame.geometry.cols();
                    let mut record = vec![
                        4, 0x11, 0, 8, 0x11, 2, 8, 0x1d, 0x46, 0, 0x89, 0x2d, 0x20, 0, 4, 0xc1,
                        0xc2, 0xc3, 0xc4,
                    ];
                    record.extend(if host_cursor {
                        [0x13, 2, column + 1]
                    } else {
                        [0x13, 1, 20]
                    });
                    apply(&mut source, &record);
                    if !host_cursor {
                        source
                            .input(InputAction::MoveTo {
                                row: 1,
                                column: usize::from(column),
                            })
                            .unwrap();
                    }
                    assert_eq!(source.input_status().cursor, cols + 8);
                    assert!(!source.input_status().cursor_visible);
                    for command in [&[4, 2][..], &[4, 3, 2, 1, 0, 2, 18][..]] {
                        let saved = apply(&mut source, command);
                        let mut target = state(wide);
                        apply(&mut target, packet(&saved));
                        assert!(!target.input_status().cursor_visible);
                        let moved = target
                            .input(InputAction::Key(InputKey::Up))
                            .unwrap()
                            .applied;
                        assert_eq!(moved.status.cursor, usize::from(column));
                        assert!(moved.status.cursor_visible);
                    }
                }
            }
        }
    }

    #[test]
    fn hidden_io_horizontal_exits_use_acs_screen_edge_positions() {
        for wide in [false, true] {
            for key in [InputKey::Left, InputKey::Right] {
                let mut display = state(wide);
                let geometry = display.frame.geometry;
                let edge = key == InputKey::Left;
                let (row, attr) = if edge {
                    (1, 1)
                } else {
                    (geometry.rows() as u8, geometry.cols() as u8 - 4)
                };
                let mut record = vec![
                    4, 0x11, 0, 8, 0x11, row, attr, 0x1d, 0x46, 0, 0x89, 0x2d, 0x20, 0, 4, 0xc1,
                    0xc2, 0xc3, 0xc4,
                ];
                record.extend([0x13, row, attr + 2]);
                let focused = apply(&mut display, &record);
                assert!(!focused.status.cursor_visible);
                let moved = display.input(InputAction::Key(key)).unwrap().applied;
                assert_eq!(
                    moved.status.cursor,
                    if edge { geometry.len() - 2 } else { 2 }
                );
                assert!(moved.status.cursor_visible);
            }
        }
    }

    #[test]
    fn malformed_highlight_tail_is_rejected_before_using_its_field_metadata() {
        let mut source = state(false);
        focus_io(&mut source);
        let saved = apply(&mut source, &[4, 2]);
        let body = packet(&saved);
        let start = body.len() - (HEADER + 2 * ENTRY);
        for (offset, replacement) in [
            (1, 0),     // count
            (3, 2),     // invalid field index
            (4, 0x80),  // reserved operand bits
            (6, 0),     // duplicate field index
            (9, 2),     // invalid active head
            (10, 0xff), // out of range anchor
            (11, 0),    // anchor is outside the specified field but inside the screen
        ] {
            let mut invalid = body.to_vec();
            invalid[start + offset] = replacement;
            let mut target = state(false);
            focus_io(&mut target);
            let before = target.input_status();
            let mut prefixed = vec![4, 0x11, 0, 8, 0x13, 1, 1];
            prefixed.extend(invalid);
            assert!(
                matches!(target.apply_record(&record(&prefixed)), Err(INVALID)),
                "offset {offset}"
            );
            assert_eq!(target.input_status(), before);
        }
    }

    #[test]
    fn sysreq_restores_the_saved_focus_and_keeps_the_entry_column() {
        let mut display = state(false);
        focus_io(&mut display);
        let opened = display
            .input(InputAction::Aid(AidKey::SysReq))
            .unwrap()
            .applied;
        assert!(opened.status.sysreq);
        assert!(opened.status.cursor_visible);
        display.input(InputAction::Key(InputKey::Reset)).unwrap();
        assert!(!display.input_status().cursor_visible);
        assert_eq!(display.input_status().cursor, 88);
        let exited = display
            .input(InputAction::Key(InputKey::Up))
            .unwrap()
            .applied;
        assert!(exited.status.cursor_visible);
        assert_eq!(exited.status.cursor, 10);
    }
}
