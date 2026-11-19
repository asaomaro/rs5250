//! Save the persistent host definitions and completed reply coordinates (programmable-mouse D4).

use super::{Cursor, Emit, Frame, FrameField, INVALID, Region};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource as D},
        limits::{DisplayLimits, Ledger},
        mouse::{Definition, Definitions, Mouse},
    },
    screen::{error::ScreenResource as R, geometry::Geometry},
};
use std::num::NonZeroU8;

pub(super) const FLAG: u16 = 0x1000;
const ABSENT: usize = u16::MAX as usize;
const HEADER: usize = 7;
const DEFINITION: usize = 4;
const FIELD: usize = 3;

#[derive(Default)]
pub(super) struct PointerPlan<'a> {
    pub(super) mouse: Mouse,
    pub(super) first: Option<usize>,
    attributes: &'a [[u8; FIELD]],
}

impl<'a> PointerPlan<'a> {
    pub(super) fn parse(
        reader: &mut Cursor<'a>,
        flags: u16,
        geometry: Geometry,
        region: Region,
        field_count: usize,
        pending_aid: u8,
    ) -> Result<Self, DisplayError> {
        if flags & FLAG == 0 {
            return Ok(Self::default());
        }
        let count = usize::from(reader.byte()?);
        let mut definitions = Definitions::default();
        if count > definitions.len() {
            return Err(INVALID);
        }
        let mut previous = None;
        for _ in 0..count {
            let event = usize::from(reader.byte()?);
            let slot = definitions.get_mut(event).ok_or(INVALID)?;
            let flags = reader.byte()?;
            let second = reader.byte()?;
            let aid = reader.byte()?;
            let definition = Definition { flags, second, aid };
            if previous.is_some_and(|before| before >= event)
                || (!definition.paired() && second != 0)
            {
                return Err(INVALID);
            }
            *slot = Some(definition);
            previous = Some(event);
        }
        let marker = read_position(reader, geometry)?;
        let first = read_position(reader, geometry)?;
        if (marker.is_some() && !region.full) || (first.is_some() && pending_aid == 0) {
            return Err(INVALID);
        }
        let attribute_count = usize::from(reader.word()?);
        if attribute_count > field_count
            || (count == 0 && marker.is_none() && first.is_none() && attribute_count == 0)
        {
            return Err(INVALID);
        }
        let (attributes, _) = reader.bytes(attribute_count * FIELD)?.as_chunks::<FIELD>();
        previous = None;
        for &[hi, lo, code] in attributes {
            let index = usize::from(u16::from_be_bytes([hi, lo]));
            if index >= field_count || code == 0 || previous.is_some_and(|before| before >= index) {
                return Err(INVALID);
            }
            previous = Some(index);
        }
        Ok(Self {
            mouse: Mouse {
                definitions,
                marker,
                ..Mouse::default()
            },
            first,
            attributes,
        })
    }

    pub(super) fn decode_fields(
        &self,
        fields: &mut [FrameField],
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        ledger.screen.charge(R::Work, self.attributes.len())?;
        for &[hi, lo, code] in self.attributes {
            let index = usize::from(u16::from_be_bytes([hi, lo]));
            fields[index].pointer_aid = NonZeroU8::new(code);
        }
        Ok(())
    }
}

fn read_position(
    reader: &mut Cursor<'_>,
    geometry: Geometry,
) -> Result<Option<usize>, DisplayError> {
    match usize::from(reader.word()?) {
        ABSENT => Ok(None),
        index if index < geometry.len() => Ok(Some(index)),
        _ => Err(INVALID),
    }
}

pub(super) struct Encoding {
    definitions: usize,
    marker: Option<usize>,
    first: Option<usize>,
    fields: usize,
}

impl Encoding {
    pub(super) fn prepare(
        frame: &Frame,
        region: Region,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        ledger
            .screen
            .charge(R::Work, frame.mouse.definitions.len() + frame.fields.len())?;
        let marker = frame.mouse.marker.filter(|_| region.full);
        let first = frame.controls.pending_aid_first;
        if marker
            .into_iter()
            .chain(first)
            .any(|at| at >= frame.geometry.len())
            || (first.is_some() && frame.controls.pending_aid == 0)
        {
            return Err(INVALID);
        }
        Ok(Self {
            definitions: frame.mouse.definitions.iter().flatten().count(),
            marker,
            first,
            fields: frame
                .fields
                .iter()
                .filter(|field| field.pointer_aid.is_some())
                .count(),
        })
    }

    pub(super) fn size(&self, limits: &DisplayLimits) -> Result<usize, DisplayError> {
        if self.definitions == 0
            && self.marker.is_none()
            && self.first.is_none()
            && self.fields == 0
        {
            return Ok(0);
        }
        let fields = limits.checked_product(D::SavedBytes, self.fields, FIELD)?;
        limits.checked_add(
            D::SavedBytes,
            HEADER + self.definitions * DEFINITION,
            fields,
        )
    }

    pub(super) fn emit(&self, frame: &Frame, writer: &mut Emit) -> Result<(), DisplayError> {
        writer.byte(u8::try_from(self.definitions).map_err(|_| INVALID)?)?;
        for (event, definition) in frame.mouse.definitions.iter().enumerate() {
            if let Some(definition) = definition {
                writer.bytes(&[
                    u8::try_from(event).map_err(|_| INVALID)?,
                    definition.flags,
                    definition.second,
                    definition.aid,
                ])?;
            }
        }
        writer.word(self.marker.unwrap_or(ABSENT))?;
        writer.word(self.first.unwrap_or(ABSENT))?;
        writer.word(self.fields)?;
        for (index, field) in frame.fields.iter().enumerate() {
            if let Some(code) = field.pointer_aid {
                writer.word(index)?;
                writer.byte(code.get())?;
            }
        }
        Ok(())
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
            input::{InputAction, InputKey, PointerButton, PointerPhase},
        },
        protocol::gds::{RecordOptions, build_record, parse_record},
        terminal_type::ScreenSize,
    };

    fn frame(body: &[u8]) -> Vec<u8> {
        build_record(2, body, RecordOptions::default()).unwrap()
    }

    fn apply(state: &mut DisplayState, body: &[u8]) -> Applied {
        state.apply_record(&frame(body)).unwrap()
    }

    fn wire(applied: &Applied) -> &[u8] {
        let [Effect::SendRecord(record)] = applied.effects.as_ref() else {
            panic!("expected exactly one logical reply");
        };
        parse_record(record.as_slice()).unwrap().data
    }

    fn state(wide: bool) -> DisplayState {
        let config = DisplayConfig {
            ccsid: if wide { 939 } else { 37 },
            alternate: if wide {
                ScreenSize::Size27x132
            } else {
                ScreenSize::Size24x80
            },
        };
        let mut state = DisplayState::new(config, DisplayLimits::default()).unwrap();
        if wide {
            apply(&mut state, &[4, 0x20, 0]);
        }
        state
    }

    fn install(state: &mut DisplayState) {
        apply(
            state,
            &[
                4, 0x11, 0, 8, 0x11, 2, 9, 0x1d, 0x40, 0, 0x8a, 0x37, 0x20, 0, 4, 0x11, 3, 9, 0x1d,
                0x40, 0, 0x8a, 0x38, 0x20, 0, 4, 0x15, 0, 15, 0xd9, 0x55, 0, 0, 0, 0xd0, 1, 5,
                0x31, 0x60, 8, 0, 0x33,
            ],
        );
    }

    fn press() -> InputAction {
        InputAction::Pointer {
            row: 4,
            column: 9,
            button: PointerButton::Left,
            phase: PointerPhase::Press,
            shifted: false,
        }
    }

    #[test]
    fn full_and_partial_saves_keep_definitions_and_fields_but_never_resume_a_gesture() {
        for wide in [false, true] {
            let mut source = state(wide);
            install(&mut source);
            source.input(press()).unwrap();
            assert!(source.frame.mouse.pair.is_some());
            let marked = source.frame.mouse.marker.unwrap();
            assert_eq!(marked, 4 * source.frame.geometry.cols() + 9);

            for (command, full) in [(&[4, 2][..], true), (&[4, 3, 20, 5, 0, 1, 10][..], false)] {
                let saved = apply(&mut source, command);
                let body = wire(&saved);
                let flags = if full { 32 } else { 38 };
                assert_ne!(u16::from_be_bytes([body[flags], body[flags + 1]]) & FLAG, 0);
                let mut target = state(wide);
                apply(&mut target, body);
                assert_eq!(
                    target.frame.mouse.definitions,
                    source.frame.mouse.definitions
                );
                assert_eq!(target.frame.mouse.marker, full.then_some(marked));
                assert!(target.frame.mouse.pair.is_none());
                assert!(target.frame.mouse.locked_aid.is_none());
                assert!(target.next_pointer_deadline().is_none());
                assert_eq!(
                    target
                        .frame
                        .fields
                        .iter()
                        .map(|f| f.pointer_aid.map(NonZeroU8::get))
                        .collect::<Vec<_>>(),
                    [Some(0x37), Some(0x38)]
                );
                assert_eq!(wire(&apply(&mut target, command)), body);
            }
        }
    }

    #[test]
    fn restore_preserves_a_completed_pointer_reply_once_in_the_next_read() {
        for wide in [false, true] {
            for command in [&[4, 2][..], &[4, 3, 20, 5, 0, 1, 10][..]] {
                let mut source = state(wide);
                install(&mut source);
                source.input(press()).unwrap();
                source
                    .input(InputAction::Pointer {
                        row: 5,
                        column: 11,
                        button: PointerButton::Right,
                        phase: PointerPhase::Click,
                        shifted: false,
                    })
                    .unwrap();
                assert!(source.frame.controls.pending_aid_first.is_some());
                let saved = apply(&mut source, command);
                let mut target = state(wide);
                apply(&mut target, wire(&saved));
                let flushed = apply(&mut target, &[4, 0x52, 0, 8]);
                assert_eq!(&wire(&flushed)[..6], &[6, 12, 0x80, 5, 10, 0x31]);
                assert!(
                    flushed.aid.queued_record.is_none(),
                    "wire saves carry no process identity"
                );
                assert!(apply(&mut target, &[4, 0x52, 0, 8]).effects.is_empty());
            }
        }
    }

    #[test]
    fn malformed_pointer_tail_rejects_the_whole_host_transaction() {
        let mut source = state(false);
        install(&mut source);
        source.input(press()).unwrap();
        for (command, partial) in [(&[4, 2][..], false), (&[4, 3, 20, 5, 0, 1, 10][..], true)] {
            let saved = apply(&mut source, command);
            let body = wire(&saved);
            let tail = body.len() - (HEADER + 2 * DEFINITION + 2 * FIELD);
            for (offset, replacement) in [
                (0, 20),                             // count
                (1, 19),                             // first event
                (5, 1),                              // duplicate event
                (7, 2),                              // second event on single
                (9, if partial { 0 } else { 0x40 }), // partial or out of bounds marker
                (11, 0),                             // first position absent when no accepted AID
                (14, 3),                             // too many field attributes
                (16, 2),                             // field index
                (17, 0),                             // zero AID on FCW
                (19, 0),                             // duplicate field index
            ] {
                let mut malformed = body.to_vec();
                malformed[tail + offset] = replacement;
                let mut with_prefix = vec![4, 0x11, 0, 0, 0xc1];
                with_prefix.extend(&malformed);
                let mut target = state(false);
                install(&mut target);
                let before = target.frame.cells[0].host;
                let definitions = target.frame.mouse.definitions;
                assert!(
                    matches!(target.apply_record(&frame(&with_prefix)), Err(INVALID)),
                    "offset {offset}"
                );
                assert_eq!(target.frame.cells[0].host, before);
                assert_eq!(target.frame.mouse.definitions, definitions);
                assert_eq!(
                    target.frame.fields[0].pointer_aid.map(NonZeroU8::get),
                    Some(0x37)
                );
            }
        }
    }

    #[test]
    fn restoring_a_screen_discards_the_current_timer_and_locked_mouse_input() {
        let mut source = state(false);
        apply(
            &mut source,
            &[
                4, 0x11, 0, 8, 0x15, 0, 19, 0xd9, 0x55, 0, 0, 0, 0x40, 1, 0, 0x31, 0x40, 3, 0,
                0x32, 0x60, 5, 0, 0x33, 4, 0x52, 0, 8,
            ],
        );
        let saved = apply(&mut source, &[4, 2]);
        source.input(press()).unwrap();
        let (due, lease) = source.next_pointer_deadline().unwrap();
        apply(&mut source, &[4, 0x11, 0x20, 0]);
        source
            .input(InputAction::Pointer {
                row: 5,
                column: 11,
                button: PointerButton::Right,
                phase: PointerPhase::Click,
                shifted: false,
            })
            .unwrap();
        assert!(source.frame.mouse.locked_aid.is_some());
        let restored = apply(&mut source, wire(&saved));
        assert!(restored.effects.is_empty());
        assert!(source.frame.mouse.locked_aid.is_none());
        assert!(source.expire_pointer(due, lease).unwrap().is_none());
        assert!(apply(&mut source, &[4, 0x11, 0, 8]).effects.is_empty());
    }

    #[test]
    fn system_request_roundtrip_keeps_the_pointer_format() {
        let mut source = state(false);
        install(&mut source);
        source.input(press()).unwrap();
        let before = source.frame.mouse.definitions;
        let marker = source.frame.mouse.marker;
        source.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        source.input(InputAction::Key(InputKey::Reset)).unwrap();
        assert_eq!(source.frame.mouse.definitions, before);
        assert_eq!(source.frame.mouse.marker, marker);
        assert_eq!(source.frame.mouse.pair.unwrap().first, marker.unwrap());
        assert_eq!(
            source.frame.fields[0].pointer_aid.map(NonZeroU8::get),
            Some(0x37)
        );
    }
}
