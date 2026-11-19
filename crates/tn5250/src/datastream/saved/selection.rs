//! Save only live FFT selection records (selection F14). The ordinary-field ordinal retains
//! their shared declaration order without adding ordering metadata to ordinary-only saves.

use super::{Cursor, Emit, Frame, FrameField, INVALID};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource as D},
        limits::{DisplayLimits, Ledger},
        scrollbar::{attached_view, valid_saved_increment, valid_saved_thumb},
        selection::{
            SelectionField, SelectionSet,
            wire::{Definition, Prepared},
        },
    },
    screen::{error::ScreenResource as R, geometry::Geometry, selection::SelectionFocus},
};

pub(super) const FLAG: u16 = 0x0100;
pub(super) const HOST_AID_FLAG: u16 = 0x0200;
const HEADER: usize = 6;
const RECORD: usize = 14;
const ABSENT: usize = u16::MAX as usize;

struct Record<'a> {
    origin: usize,
    before: usize,
    mdt: bool,
    unregistered: bool,
    scrollbar_mdt: bool,
    thumb: u8,
    increment: u32,
    operands: &'a [u8],
    states: &'a [u8],
}

impl<'a> Record<'a> {
    fn read(reader: &mut Cursor<'a>) -> Result<Self, DisplayError> {
        let origin = usize::from(reader.word()?);
        let length = usize::from(reader.word()?);
        let slots = usize::from(reader.word()?);
        let before = usize::from(reader.word()?);
        let flags = reader.byte()?;
        let thumb = reader.byte()?;
        if flags & !7 != 0 {
            return Err(INVALID);
        }
        Ok(Self {
            origin,
            before,
            mdt: flags & 1 != 0,
            unregistered: flags & 2 != 0,
            scrollbar_mdt: flags & 4 != 0,
            thumb,
            increment: reader.dword()?,
            operands: reader.bytes(length)?,
            states: reader.bytes(slots)?,
        })
    }

    fn valid_scrollbar(&self, prepared: &Prepared<'_>) -> bool {
        let Some(bar) = prepared.scrollbar() else {
            return !self.unregistered
                && !self.scrollbar_mdt
                && self.thumb == 0
                && self.increment == 0;
        };
        let view = attached_view(bar);
        !(self.unregistered && self.scrollbar_mdt)
            && (self.thumb == 0 || valid_saved_thumb(view, self.thumb))
            && valid_saved_increment(view, self.increment)
    }

    fn prepare(
        &self,
        geometry: Geometry,
        ledger: &mut Ledger,
    ) -> Result<Prepared<'a>, DisplayError> {
        ledger.screen.charge(R::Work, self.operands.len())?;
        Definition::parse(self.operands, self.origin, geometry)
            .map_err(|_| INVALID)?
            .ok_or(INVALID)?
            .prepare(ledger)?
            .map_err(|_| INVALID)
    }
}

#[derive(Default)]
pub(super) struct SelectionPlan<'a> {
    count: usize,
    fields: usize,
    focus: Option<SelectionFocus>,
    records: &'a [u8],
    retained: usize,
}

impl<'a> SelectionPlan<'a> {
    pub(super) fn parse(
        reader: &mut Cursor<'a>,
        geometry: Geometry,
        ordinary_count: usize,
        flags: u16,
        ledger: &mut Ledger,
    ) -> Result<Self, DisplayError> {
        if flags & FLAG == 0 {
            return Ok(Self::default());
        }
        let limits = ledger.limits();
        let count = usize::from(reader.word()?);
        let active = usize::from(reader.word()?);
        let choice = usize::from(reader.word()?);
        let focus = match (active, choice) {
            (ABSENT, ABSENT) => None,
            (i, j) if i < count && j != ABSENT => Some(SelectionFocus {
                field: i,
                choice: j,
            }),
            _ => return Err(INVALID),
        };
        if count == 0 {
            return Err(INVALID);
        }
        limits
            .screen
            .checked_add(R::Fields, ordinary_count, count)?;
        let start = reader.at;
        let mut retained = 0;
        let mut logical_count = ordinary_count;
        let mut previous = 0;
        for index in 0..count {
            let record = Record::read(reader)?;
            if record.before < previous || record.before > ordinary_count {
                return Err(INVALID);
            }
            previous = record.before;
            let prepared = record.prepare(geometry, ledger)?;
            if !record.valid_scrollbar(&prepared) {
                return Err(INVALID);
            }
            let registered = prepared.field_count() - usize::from(record.unregistered);
            logical_count = limits
                .screen
                .checked_add(R::Fields, logical_count, registered)?;
            retained = limits.checked_add(D::RetainedBytes, retained, prepared.retained_bytes())?;
            let active_choice = focus
                .filter(|focus| focus.field == index)
                .map(|focus| focus.choice);
            ledger
                .screen
                .charge(R::Work, record.operands.len() + record.states.len())?;
            if !prepared.valid_saved_state(record.states, active_choice) {
                return Err(INVALID);
            }
        }
        Ok(Self {
            count,
            fields: logical_count - ordinary_count,
            focus,
            records: &reader.bytes[start..reader.at],
            retained,
        })
    }

    pub(super) fn count(&self) -> usize {
        self.count
    }

    pub(super) fn fields(&self) -> usize {
        self.fields
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.retained
    }

    pub(super) fn decode(
        self,
        geometry: Geometry,
        ccsid: u32,
        fields: &mut [FrameField],
        ledger: &mut Ledger,
    ) -> Result<SelectionSet, DisplayError> {
        let limits = ledger.limits();
        ledger.reserve(limits.checked_product(
            D::WorkingBytes,
            self.count,
            size_of::<SelectionField>(),
        )?)?;
        let mut reader = Cursor {
            bytes: self.records,
            at: 0,
        };
        let mut selections = Vec::with_capacity(self.count);
        let mut ordinary = 0;
        for index in 0..self.count {
            let record = Record::read(&mut reader)?;
            for (offset, field) in fields[ordinary..record.before].iter_mut().enumerate() {
                field.order = (ordinary + offset + index + 1) * 2;
            }
            ordinary = record.before;
            let prepared = record.prepare(geometry, ledger)?;
            let mut field = prepared.build((ordinary + index + 1) * 2, ccsid, ledger)?;
            field.mdt = record.mdt;
            field.scroll_increment = record.increment;
            field.scrollbar_registered &= !record.unregistered;
            field.scrollbar_mdt = record.scrollbar_mdt;
            if record.thumb != 0
                && let Some(bar) = &mut field.scrollbar
            {
                bar.thumb_offset = record.thumb;
            }
            for (choice, &selected) in field.choices.iter_mut().zip(record.states) {
                if let Some(choice) = choice {
                    choice.selected = selected != 0;
                }
            }
            selections.push(field);
        }
        for (offset, field) in fields[ordinary..].iter_mut().enumerate() {
            field.order = (ordinary + offset + self.count + 1) * 2;
        }
        Ok(SelectionSet {
            scrollbars: Box::new([]),
            fields: selections.into_boxed_slice(),
            focus: self.focus,
        })
    }
}

pub(super) fn size(frame: &Frame, limits: &DisplayLimits) -> Result<usize, DisplayError> {
    let mut bytes = 0;
    for field in frame.selections.fields.iter().filter(|field| field.live) {
        let record = limits.checked_add(D::SavedBytes, RECORD, field.operands.len())?;
        let record = limits.checked_add(D::SavedBytes, record, field.choices.len())?;
        bytes = limits.checked_add(D::SavedBytes, bytes, record)?;
    }
    if bytes == 0 {
        return Ok(0);
    }
    limits.checked_add(D::SavedBytes, HEADER, bytes)
}

pub(super) fn emit(frame: &Frame, writer: &mut Emit) -> Result<(), DisplayError> {
    let live = frame
        .selections
        .fields
        .iter()
        .enumerate()
        .filter(|(_, field)| field.live);
    let count = live.clone().count();
    if count == 0 {
        return Ok(());
    }
    let focus = frame.selections.focus;
    let active = focus.and_then(|focus| live.clone().position(|(index, _)| index == focus.field));
    writer.word(count)?;
    writer.word(active.unwrap_or(ABSENT))?;
    writer.word(active.and(focus).map_or(ABSENT, |focus| focus.choice))?;
    let mut ordinary = frame.fields.iter().peekable();
    let mut before = 0;
    for (_, field) in live {
        while ordinary.next_if(|item| item.order < field.order).is_some() {
            before += 1;
        }
        writer.word(field.origin)?;
        writer.word(field.operands.len())?;
        writer.word(field.choices.len())?;
        writer.word(before)?;
        let unregistered = field.scrollbar.is_some() && !field.scrollbar_registered;
        let flags =
            u8::from(field.mdt) | u8::from(unregistered) << 1 | u8::from(field.scrollbar_mdt) << 2;
        writer.byte(flags)?;
        let thumb = field.scrollbar.map_or(0, |bar| {
            let (initial, _) = crate::datastream::scrollbar::initial_thumb(
                crate::screen::scrollbar::ScrollbarAxis::Vertical,
                bar.rows,
                bar.total_rows,
                bar.rows_above,
            );
            if initial == u32::from(bar.thumb_offset) {
                0
            } else {
                bar.thumb_offset
            }
        });
        writer.byte(thumb)?;
        writer.dword(field.scroll_increment)?;
        writer.bytes(&field.operands)?;
        for choice in &field.choices {
            writer.byte(u8::from(choice.is_some_and(|choice| choice.selected)))?;
        }
    }
    Ok(())
}

pub(super) fn is_host_aid(code: u8) -> bool {
    code != 0 && crate::aid_keys::aid_key_for_code(code).is_none()
}
