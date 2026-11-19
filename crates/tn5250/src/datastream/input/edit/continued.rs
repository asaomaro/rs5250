//! Registration order joins the physical spans; ACS reserveRoomForContField also compares
//! real addresses before shifting. The private candidate protects bytes in both orders (F9/F10).

use super::{Buffer, Outcome, character_gate, empty_cell, put_prepared};
use crate::{
    datastream::{
        continued,
        error::{DisplayError, DisplayResource as D},
        frame::{DbcsRole, Frame, PhysicalCell},
        limits::Ledger,
        write,
    },
    screen::{
        error::ScreenResource as R,
        field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, Shift},
    },
};
use std::ops::Range;

pub(super) struct Segment {
    pub(super) id: usize,
    pub(super) physical: Range<usize>,
    pub(super) base: usize,
}

impl Segment {
    /// Convert this segment's physical width to the corresponding range in the edit buffer.
    pub(super) fn logical(&self) -> Range<usize> {
        self.base..self.base + self.physical.len()
    }
}

pub(super) struct Chain {
    pub(super) segments: Vec<Segment>,
    pub(super) current: usize,
    pub(super) width: usize,
}

/// A host Unicode run can supply explicit cell roles even in a member without a CCSID FCW.
pub(super) fn has_unicode(
    frame: &Frame,
    id: usize,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    let declarations = continued::chain(&frame.fields, id, ledger)?;
    for entry in &frame.fields[declarations] {
        ledger.screen.charge(R::Work, 1)?;
        let spec = entry.spec;
        if spec.continued == ContinuedSegment::None {
            continue;
        }
        if spec.unicode.is_some() {
            return Ok(true);
        }
        if let Some(cells) = frame.cells.get(spec.start..spec.start + spec.len) {
            ledger.screen.charge(R::Work, cells.len())?;
            if cells.iter().any(|cell| cell.unicode.is_some()) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

impl Chain {
    /// Borrowed declarations define admission and bounds before candidate cells are copied.
    fn plain(frame: &Frame, id: usize, ledger: &mut Ledger) -> Result<Self, DisplayError> {
        let chain = Self::new(frame, id, ledger)?;
        for segment in &chain.segments {
            let spec = frame.fields[segment.id].spec;
            let cells = &frame.cells[segment.physical.clone()];
            ledger.screen.charge(R::Work, cells.len())?;
            if spec.dbcs != DbcsType::None
                || spec.unicode.is_some()
                || cells
                    .iter()
                    .any(|cell| cell.unicode.is_some() || cell.dbcs != DbcsRole::None)
            {
                return Err(DisplayError::UnsupportedFeature(
                    crate::datastream::error::UnsupportedFeature::FieldControl,
                ));
            }
        }
        Ok(chain)
    }

    /// Resolve one declared chain into distinct active physical spans before an editor uses it.
    pub(super) fn new(frame: &Frame, id: usize, ledger: &mut Ledger) -> Result<Self, DisplayError> {
        Self::with_width(frame, id, ledger, |_, spec, _| Ok(spec.len))
    }

    /// A Unicode member has fewer editable cells than its display declaration can occupy.
    pub(super) fn for_input(
        frame: &Frame,
        id: usize,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        Self::with_width(
            frame,
            id,
            ledger,
            crate::datastream::field::effective_input_len,
        )
    }

    fn with_width(
        frame: &Frame,
        id: usize,
        ledger: &mut Ledger,
        extent: impl Fn(&Frame, &FieldSpec, &mut Ledger) -> Result<usize, DisplayError>,
    ) -> Result<Self, DisplayError> {
        let range = continued::chain(&frame.fields, id, ledger)?;
        let limits = ledger.limits();
        ledger.reserve(limits.checked_product(
            D::WorkingBytes,
            range.len(),
            size_of::<Segment>(),
        )?)?;
        let mut segments: Vec<Segment> = Vec::with_capacity(range.len());
        let mut width = 0;
        let mut current = None;
        for i in range {
            ledger.screen.charge(R::Work, 1)?;
            let spec = frame.fields[i].spec;
            if spec.continued == ContinuedSegment::None {
                continue;
            }
            let span_len = extent(frame, &spec, ledger)?;
            let end = spec
                .start
                .checked_add(span_len)
                .ok_or(DisplayError::InvalidFrame)?;
            let physical = spec.start..end;
            let cells = frame
                .cells
                .get(physical.clone())
                .ok_or(DisplayError::InvalidFrame)?;
            ledger.screen.charge(R::Work, segments.len())?;
            if cells.is_empty()
                || segments.iter().any(|segment| {
                    segment.physical.start < end && spec.start < segment.physical.end
                })
            {
                return Err(DisplayError::InvalidFrame);
            }
            if i == id {
                current = Some(segments.len());
            }
            segments.push(Segment {
                id: i,
                physical,
                base: width,
            });
            width = limits.screen.checked_add(R::Cells, width, span_len)?;
        }
        Ok(Self {
            segments,
            current: current.ok_or(DisplayError::InvalidFrame)?,
            width,
        })
    }

    /// Assemble only the cells in the continued field so gap fillers and independent fields stay in place.
    pub(super) fn buffer(
        &self,
        frame: &Frame,
        ledger: &mut Ledger,
    ) -> Result<Buffer, DisplayError> {
        let limits = ledger.limits();
        ledger.reserve(limits.checked_product(
            D::WorkingBytes,
            self.width,
            size_of::<PhysicalCell>(),
        )?)?;
        ledger.screen.charge(R::Work, self.width)?;
        let mut cells = Vec::with_capacity(self.width);
        for segment in &self.segments {
            cells.extend_from_slice(&frame.cells[segment.physical.clone()]);
        }
        Ok(Buffer { start: 0, cells })
    }

    /// Reverse shifting compares physical addresses, while data moves through declared predecessors (F9/F13).
    pub(super) fn insert(
        &self,
        buffer: &mut Buffer,
        (position, caret): (usize, usize),
        width: usize,
        payload: impl Fn(&Segment) -> Range<usize>,
        ledger: &mut Ledger,
    ) -> Result<bool, DisplayError> {
        let last = payload(self.segments.last().ok_or(DisplayError::InvalidFrame)?);
        let edited = caret..caret + width;
        ledger.screen.charge(R::Work, width * 2)?;
        if last.len() < width
            || (width == 1 && caret == last.end - 1)
            || buffer.cells[last.end - width..last.end]
                .iter()
                .copied()
                .any(|cell| !empty_cell(cell))
        {
            return Ok(false);
        }
        let required = buffer.cells[edited.clone()]
            .iter()
            .enumerate()
            .fold(0u8, |result, (index, &cell)| {
                result | (u8::from(!empty_cell(cell)) << index)
            });
        let carried_bit = |source| {
            if edited.contains(&source) {
                1u8 << (source - caret)
            } else {
                0
            }
        };
        let mut carried_tail = false;
        let mut carried = 0;
        for (index, segment) in self.segments.iter().enumerate().rev() {
            let slots = payload(segment);
            if slots.len() < width {
                return Ok(false);
            }
            let tail = slots.end - width;
            for destination in (slots.start + width..slots.end).rev() {
                ledger.screen.charge(R::Work, 1)?;
                let source = destination - width;
                if segment.physical.start + source - segment.base < position {
                    return Ok(carried & required == required);
                }
                if destination >= tail && !carried_tail && !empty_cell(buffer.cells[destination]) {
                    return Ok(false);
                }
                carry_cell(buffer, source, destination);
                carried |= carried_bit(source);
            }
            ledger.screen.charge(R::Work, 1)?;
            let carry_predecessor = index > 0 && index != self.current;
            if carry_predecessor {
                let previous = payload(&self.segments[index - 1]);
                if previous.len() < width {
                    return Ok(false);
                }
                ledger.screen.charge(R::Work, width)?;
                for offset in 0..width {
                    let destination = slots.start + offset;
                    if destination >= tail
                        && !carried_tail
                        && !empty_cell(buffer.cells[destination])
                    {
                        return Ok(false);
                    }
                    let source = previous.end - width + offset;
                    carry_cell(buffer, source, destination);
                    carried |= carried_bit(source);
                }
            }
            carried_tail = carry_predecessor;
        }
        Ok(carried & required == required)
    }

    /// Charge copying, MDT, and finalization against the candidate's existing transaction budget.
    pub(super) fn commit(
        &self,
        frame: &mut Frame,
        buffer: Buffer,
        cursor: usize,
        completed: bool,
        ledger: &mut Ledger,
    ) -> Result<Outcome, DisplayError> {
        if cursor >= frame.cells.len() {
            return Err(DisplayError::InvalidAddress { offset: 0 });
        }
        self.write_cells(frame, &buffer, ledger)?;
        let id = self.segments[self.current].id;
        super::modified(frame, id, ledger)?;
        frame.controls.cursor = cursor;
        write::finalize(frame, ledger)?;
        Ok(super::complete_field(frame, id, completed))
    }

    /// Copy a bounded candidate without applying keyboard metadata.
    pub(super) fn write_cells(
        &self,
        frame: &mut Frame,
        buffer: &Buffer,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        ledger.screen.charge(R::Work, self.width)?;
        for segment in &self.segments {
            frame.cells[segment.physical.clone()].copy_from_slice(&buffer.cells[segment.logical()]);
        }
        Ok(())
    }
}

/// NLS is format at the physical destination, even when the originating cell was in a different segment.
pub(super) fn carry_cell(buffer: &mut Buffer, source: usize, destination: usize) {
    let mut cell = buffer.cells[source];
    cell.nls = buffer.cells[destination].nls;
    buffer.cells[destination] = cell;
}

/// Source setMDT repairs the current and head bits, while every continued member carries the tag.
pub(super) fn mark_modified(
    frame: &mut Frame,
    id: usize,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let range = continued::chain(&frame.fields, id, ledger)?;
    let head = frame.fields[range.start].spec;
    if range.start != id && head.start > 0 {
        frame.physical_mut(head.start - 1)?.input_mdt = true;
    }
    for field in &mut frame.fields[range] {
        ledger.screen.charge(R::Work, 1)?;
        if field.spec.continued != ContinuedSegment::None {
            field.spec.ffw = Ffw::new(field.spec.ffw.raw() | 0x0800);
        }
    }
    Ok(())
}

/// Plain continued segments retain SF's declared cell extent and share the usual character gates.
pub(super) fn character(
    frame: &mut Frame,
    id: usize,
    end: usize,
    ch: char,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let position = frame.controls.cursor;
    let field = frame.fields[id];
    let chain = Chain::plain(frame, id, ledger)?;
    let segment = &chain.segments[chain.current];
    let next = chain.segments.get(chain.current + 1);
    // Reused SF can set signed numeric on an existing segment. Its sign slot and exit are local (F11).
    let signed = field.spec.ffw.shift() == Shift::SignedNumeric;
    let Some(last_data) = end
        .checked_sub(1 + usize::from(signed))
        .filter(|&last| last >= field.spec.start)
    else {
        return Ok(reject(18));
    };
    let completed = position == last_data && (signed || next.is_none());
    if completed && field.spec.ffw.requires_exit() && frame.controls.field_exited {
        return Ok(reject(24));
    }
    let value = super::super::character::classify(ch, &field, ccsid, ledger)?;
    if let Some(code) = character_gate(&field.spec, position, end, &value, ledger)? {
        return Ok(reject(code));
    }
    let mut buffer = chain.buffer(frame, ledger)?;
    let caret = segment.base + position - segment.physical.start;
    if frame.controls.insert_mode
        && !chain.insert(&mut buffer, (position, caret), 1, Segment::logical, ledger)?
    {
        return Ok(reject(18));
    }
    let prepared = match super::super::character::encode(value, ledger) {
        Ok(prepared) => prepared,
        Err(DisplayError::Encoding) => return Ok(Outcome::Encoding),
        Err(error) => return Err(error),
    };
    put_prepared(&mut buffer, caret, prepared, ledger)?;
    let cursor = if completed && !frame.controls.insert_mode {
        position
    } else if position + 1 < end || (signed && position == end - 1) {
        position + 1
    } else {
        next.map_or(position, |segment| segment.physical.start)
    };
    chain.commit(frame, buffer, cursor, completed, ledger)
}

/// Character deletion compacts the suffix in declaration order and clears the last cell.
pub(super) fn delete(
    frame: &mut Frame,
    id: usize,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    if frame.fields[id].spec.ffw.bypass() {
        return Ok(reject(101));
    }
    let chain = Chain::plain(frame, id, ledger)?;
    let segment = &chain.segments[chain.current];
    let caret = segment.base + position - segment.physical.start;
    let mut buffer = chain.buffer(frame, ledger)?;
    buffer.left(caret, caret + 1, chain.width, ledger)?;
    chain.commit(frame, buffer, position, false, ledger)
}

/// A physical predecessor at a member start is replaced by the declared previous segment's last cell.
pub(super) fn backspace_target(
    frame: &Frame,
    cursor: usize,
    previous: usize,
    ledger: &mut Ledger,
) -> Result<usize, DisplayError> {
    let Some((id, _)) = super::field_at(frame, cursor, ledger)? else {
        return Ok(previous);
    };
    let spec = frame.fields[id].spec;
    if cursor == spec.start
        && matches!(
            spec.continued,
            ContinuedSegment::Middle | ContinuedSegment::Last
        )
    {
        let range = continued::chain(&frame.fields, id, ledger)?;
        for segment in (range.start..id).rev() {
            ledger.screen.charge(R::Work, 1)?;
            let field = frame.fields[segment];
            if field.spec.continued != ContinuedSegment::None {
                if field.spec.unicode.is_some()
                    && let Ok(span) = super::data_span(frame, segment, ledger)?
                {
                    let signed = usize::from(field.spec.ffw.shift() == Shift::SignedNumeric);
                    if span.end - span.start > signed {
                        return Ok(span.end - 1 - signed);
                    }
                }
                return field
                    .spec
                    .start
                    .checked_add(field.spec.len - 1)
                    .ok_or(DisplayError::InvalidFrame);
            }
        }
    }
    Ok(previous)
}

fn reject(code: u8) -> Outcome {
    Outcome::Operator { code, cursor: None }
}

#[cfg(test)]
mod tests {
    use super::super::super::navigation;
    use crate::{
        datastream::{
            DisplayConfig, DisplayState,
            effects::Effect,
            input::edit::{Erase, Outcome, delete, erase},
            limits::{DisplayLimits, Ledger},
        },
        protocol::gds::{RecordOptions, build_record, parse_record},
        terminal_type::ScreenSize,
    };

    const HEAD: usize = 329;
    const INDEPENDENT: usize = 409;

    fn apply(state: &mut DisplayState, body: &[u8]) -> crate::datastream::apply::Applied {
        state
            .apply_record(&build_record(2, body, RecordOptions::default()).unwrap())
            .unwrap()
    }

    fn fixture(reversed: bool, flag: u8) -> (DisplayState, usize, usize) {
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let (middle, last) = if reversed { (9, 7) } else { (7, 9) };
        let mut body = vec![4, 0x11, 0, 8];
        for (row, role, ffw, text) in [
            (
                5,
                Some(1),
                flag,
                &[0xc1, 0, 0xc3, 0xc4, 0, 0xc6, 0xc7, 0xc8][..],
            ),
            (6, None, 0, &[0xc4, 0xc5][..]),
            (middle, Some(3), 0, &[0xe8, 0xe9][..]),
            (
                last,
                Some(2),
                0,
                if reversed { &[0xe2, 0xe3][..] } else { &[] },
            ),
            (10, None, 0, &[0xc6, 0xc7][..]),
        ] {
            body.extend_from_slice(&[0x11, row, 9, 0x1d, 0x40, ffw]);
            if let Some(role) = role {
                body.extend_from_slice(&[0x86, role]);
            }
            body.extend_from_slice(&[0x20, 0, 8, 0x10, 0, text.len() as u8]);
            body.extend_from_slice(text);
        }
        apply(&mut state, &body);
        (
            state,
            (usize::from(middle) - 1) * 80 + 9,
            (usize::from(last) - 1) * 80 + 9,
        )
    }

    fn type_q(state: &mut DisplayState, cursor: usize, insert: bool) -> Outcome {
        type_key(state, cursor, 'Q', insert)
    }

    fn type_key(state: &mut DisplayState, cursor: usize, ch: char, insert: bool) -> Outcome {
        state.frame.controls.cursor = cursor;
        state.frame.controls.insert_mode = insert;
        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        navigation::character(&mut state.frame, ch, 37, &state.limits, &mut ledger).unwrap()
    }

    fn bytes(state: &DisplayState, start: usize) -> Vec<u8> {
        state.frame.cells[start..start + 8]
            .iter()
            .map(|cell| cell.host)
            .collect()
    }

    #[test]
    fn plain_chain_inserts_deletes_and_returns_one_modified_field() {
        let (mut state, middle, _) = fixture(false, 0);
        assert!(matches!(
            type_q(&mut state, HEAD + 2, true),
            Outcome::Accepted { .. }
        ));
        assert_eq!(
            bytes(&state, HEAD),
            [0xc1, 0, 0xd8, 0xc3, 0xc4, 0, 0xc6, 0xc7]
        );
        assert_eq!(bytes(&state, middle), [0xc8, 0xe8, 0xe9, 0, 0, 0, 0, 0]);
        assert_eq!(bytes(&state, INDEPENDENT), [0xc4, 0xc5, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            state
                .frame
                .fields
                .iter()
                .map(|f| f.spec.ffw.modified())
                .collect::<Vec<_>>(),
            [true, false, true, true, false]
        );
        state.frame.controls.cursor = middle;
        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        assert!(matches!(
            delete(&mut state.frame, true, &state.limits, &mut ledger).unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(state.frame.controls.cursor, HEAD + 7);
        let applied = apply(&mut state, &[4, 0x83]);
        let record = applied
            .effects
            .iter()
            .find_map(|effect| match effect {
                Effect::SendRecord(bytes) => Some(bytes),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            &parse_record(record.as_slice()).unwrap().data[3..],
            &[
                0x11, 5, 10, 0xc1, 0, 0xd8, 0xc3, 0xc4, 0, 0xc6, 0xc8, 0xe8, 0xe9
            ]
        );
    }

    #[test]
    fn plain_chain_completion_and_reverse_insert_keep_owned_values() {
        let (mut state, middle, last) = fixture(false, 0);
        assert!(matches!(
            type_q(&mut state, HEAD + 7, false),
            Outcome::Accepted { .. }
        ));
        assert_eq!(state.frame.controls.cursor, middle);
        assert!(matches!(
            type_q(&mut state, last + 7, false),
            Outcome::Accepted { .. }
        ));
        assert_eq!(state.frame.controls.cursor, INDEPENDENT);
        let (mut state, middle, last) = fixture(true, 0);
        assert_eq!(
            type_q(&mut state, middle, true),
            Outcome::Operator {
                code: 18,
                cursor: None
            }
        );
        assert_eq!(bytes(&state, middle), [0xe8, 0xe9, 0, 0, 0, 0, 0, 0]);
        assert!(!state.frame.controls.master_mdt);
        assert!(matches!(
            type_q(&mut state, last, true),
            Outcome::Accepted { .. }
        ));
        assert_eq!(bytes(&state, last), [0xd8, 0xe2, 0xe3, 0, 0, 0, 0, 0]);
        assert_eq!(bytes(&state, middle), [0xc8, 0xe8, 0xe9, 0, 0, 0, 0, 0]);
        let (mut state, _, last) = fixture(false, 0x80);
        assert_eq!(
            type_q(&mut state, last + 7, false),
            Outcome::Aid(crate::aid_keys::AidKey::Enter)
        );
        assert_eq!(state.frame.controls.cursor, last + 7);
    }

    #[test]
    fn plain_chain_uses_the_reused_segments_local_input_flags() {
        for insert in [false, true] {
            let (mut state, middle, _) = fixture(false, 0);
            apply(
                &mut state,
                &[4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x47, 0, 0x20, 0, 8],
            );
            assert!(matches!(
                type_key(&mut state, HEAD + 6, '1', insert),
                Outcome::Accepted { completion: None }
            ));
            assert_eq!(state.frame.controls.cursor, HEAD + 6 + usize::from(insert));
            assert!(state.frame.controls.field_exited && state.frame.fields[0].exit_ready);
            assert_eq!(state.frame.cells[HEAD + 6].host, 0xf1);
            assert_eq!(
                state.frame.cells[middle].host,
                if insert { 0xc8 } else { 0xe8 }
            );
        }

        let (mut state, middle, _) = fixture(false, 0);
        apply(
            &mut state,
            &[4, 0x11, 0, 8, 0x11, 7, 9, 0x1d, 0x60, 0, 0x20, 0, 8],
        );
        assert_eq!(
            type_q(&mut state, middle, false),
            Outcome::Operator {
                code: 5,
                cursor: None
            }
        );
        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        assert_eq!(
            delete(&mut state.frame, false, &state.limits, &mut ledger).unwrap(),
            Outcome::Operator {
                code: 101,
                cursor: None
            }
        );
        assert!(!state.frame.controls.master_mdt);
        assert_eq!(state.frame.cells[middle].host, 0xe8);
    }

    #[test]
    fn continued_eof_field_exit_and_global_erase_select_the_right_suffix() {
        let (mut state, middle, last) = fixture(true, 0);
        let before = bytes(&state, HEAD);
        state.frame.controls.cursor = middle + 1;
        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        assert!(matches!(
            navigation::key(
                &mut state.frame,
                navigation::Key::FieldExit,
                37,
                &state.limits,
                &mut ledger
            )
            .unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(state.frame.controls.cursor, 729);
        assert_eq!(bytes(&state, HEAD), before);
        assert_eq!(bytes(&state, middle), [0xe8, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(bytes(&state, last), [0; 8]);

        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        assert!(matches!(
            erase(&mut state.frame, Erase::Input, &state.limits, &mut ledger).unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(bytes(&state, HEAD), [0; 8]);
        assert_eq!(bytes(&state, middle), [0; 8]);
        assert_eq!(bytes(&state, INDEPENDENT), [0xc4, 0xc5, 0, 0, 0, 0, 0, 0]);
        assert!(state.frame.fields[0].spec.ffw.modified());

        let (mut state, middle, _) = fixture(false, 0);
        apply(
            &mut state,
            &[4, 0x11, 0, 8, 0x11, 7, 9, 0x1d, 0x43, 0, 0x20, 0, 8],
        );
        let before = bytes(&state, middle);
        state.frame.controls.cursor = middle + 1;
        assert_eq!(
            navigation::key(
                &mut state.frame,
                navigation::Key::FieldMinus,
                37,
                &state.limits,
                &mut Ledger::new(state.limits, 0).unwrap()
            )
            .unwrap(),
            Outcome::Operator {
                code: 22,
                cursor: None
            }
        );
        assert_eq!(bytes(&state, middle), before);
    }

    #[test]
    fn continued_dup_fills_following_segments_while_field_mark_stays_local() {
        let (mut state, middle, last) = fixture(false, 0);
        apply(
            &mut state,
            &[4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x50, 0, 0x20, 0, 8],
        );
        state.frame.controls.cursor = HEAD + 3;
        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        assert!(matches!(
            navigation::key(
                &mut state.frame,
                navigation::Key::Dup,
                37,
                &state.limits,
                &mut ledger
            )
            .unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(
            bytes(&state, HEAD),
            [0xc1, 0, 0xc3, 0x1c, 0x1c, 0x1c, 0x1c, 0x1c]
        );
        assert_eq!(bytes(&state, middle), [0x1c; 8]);
        assert_eq!(bytes(&state, last), [0x1c; 8]);
        assert_eq!(state.frame.controls.cursor, INDEPENDENT);

        let (mut state, middle, last) = fixture(false, 0);
        apply(
            &mut state,
            &[4, 0x11, 0, 8, 0x11, 7, 9, 0x1d, 0x50, 0, 0x20, 0, 8],
        );
        state.frame.controls.cursor = middle + 1;
        let mut ledger = Ledger::new(state.limits, 0).unwrap();
        assert!(matches!(
            navigation::key(
                &mut state.frame,
                navigation::Key::FieldMark,
                37,
                &state.limits,
                &mut ledger
            )
            .unwrap(),
            Outcome::Accepted { .. }
        ));
        assert_eq!(bytes(&state, middle), [0xe8, 0x1e, 0, 0, 0, 0, 0, 0]);
        assert_eq!(bytes(&state, last), [0; 8]);
        assert_eq!(state.frame.controls.cursor, middle + 2);
    }
}
