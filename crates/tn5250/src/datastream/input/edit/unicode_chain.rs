//! Insert and Delete reuse the registered chain but size each candidate member by
//! its actual data slots and UTF-16 budget (wrap-and-unicode D4/F8).

use super::{
    Buffer, Outcome, Span, character_gate,
    continued::{Chain, Segment},
    data_span, glyph_span, null_cell, put_prepared,
};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource as D},
        field::{effective_input_len_from, host_byte_capacity},
        frame::{DbcsRole, Frame, PhysicalCell, Translated, UnicodeRole},
        input::character::{self, Prepared},
        limits::{DisplayLimits, Ledger},
    },
    screen::{
        error::ScreenResource as R,
        field::{DbcsType, Shift},
    },
};

#[derive(Clone, Copy)]
struct Member {
    span: Span,
    writable_end: usize,
    units: Option<usize>,
    wide: bool,
}
impl Member {
    fn read(
        frame: &Frame,
        seg: &Segment,
        ledger: &mut Ledger,
    ) -> Result<Option<Self>, DisplayError> {
        let field = frame.fields[seg.id];
        let spec = field.spec;
        let structural =
            spec.dbcs == DbcsType::Only || (spec.dbcs == DbcsType::Either && field.either_active);
        let signed = spec.ffw.shift() == Shift::SignedNumeric;
        let Ok(mut span) = data_span(frame, seg.id, ledger)? else {
            return Ok(None);
        };
        if signed {
            span.end = span.end.checked_sub(1).ok_or(DisplayError::InvalidFrame)?;
        }
        if span.start >= span.end || span.end > seg.physical.end || spec.ffw.bypass() {
            return Ok(None);
        }
        let units = if spec.unicode.is_some() {
            let Some(capacity) = host_byte_capacity(spec) else {
                return Ok(None);
            };
            let total = (capacity.min(spec.len)) / 2;
            let Some(count) = total.checked_sub(2 * usize::from(structural) + usize::from(signed))
            else {
                return Ok(None);
            };
            Some(count)
        } else {
            None
        };
        let writable_end = if units.is_some() && !structural && !signed {
            seg.physical.end
        } else {
            span.end
        };
        Ok(Some(Self {
            span,
            writable_end,
            units,
            wide: structural || spec.dbcs == DbcsType::Pure,
        }))
    }
}

#[derive(Clone, Copy)]
enum Glyph {
    Received {
        span: Span,
        units: usize,
        padding: bool,
    },
    Typed(Prepared),
}
impl Glyph {
    fn read(
        frame: &Frame,
        at: usize,
        end: usize,
        ledger: &mut Ledger,
    ) -> Result<Option<Self>, DisplayError> {
        let span = glyph_span(frame, at, ledger)?;
        if span.start != at || span.end > end {
            return Ok(None);
        }
        let cells = &frame.cells[span.start..span.end];
        if cells
            .iter()
            .any(|cell| cell.field_attribute || cell.input_mdt)
        {
            return Ok(None);
        }
        let units = if cells.len() == 4 {
            2
        } else {
            match cells[0].translated {
                Translated::WireUnit(0xffff) => 0,
                Translated::WireUnit(_) => 1,
                Translated::Scalar(ch) => ch.len_utf16(),
            }
        };
        let padding = cells.iter().all(|cell| is_padding(*cell));
        Ok(Some(Self::Received {
            span,
            units,
            padding,
        }))
    }

    fn padding(self) -> bool {
        matches!(self, Self::Received { padding: true, .. })
    }

    fn units(self) -> usize {
        match self {
            Self::Received { units, .. } => units,
            Self::Typed(value) => value.input.len_utf16(),
        }
    }

    fn width(self) -> usize {
        match self {
            Self::Received { span, .. } => span.end - span.start,
            Self::Typed(value) => value.columns.count(),
        }
    }

    fn write(
        self,
        frame: &Frame,
        buffer: &mut Buffer,
        at: usize,
        width: usize,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        match self {
            Self::Typed(value) => put_prepared(buffer, at, value, ledger),
            Self::Received { span, padding, .. } => {
                ledger.screen.charge(R::Work, width)?;
                for offset in 0..width {
                    let mut cell = if padding {
                        null_cell(buffer.cells[at + offset])
                    } else {
                        frame.cells[span.start + offset]
                    };
                    if padding && width == 2 {
                        cell.dbcs = if offset == 0 {
                            DbcsRole::Lead
                        } else {
                            DbcsRole::Trail
                        };
                    }
                    cell.nls = buffer.cells[at + offset].nls;
                    cell.attribute = buffer.cells[at + offset].attribute;
                    buffer.cells[at + offset] = cell;
                }
                Ok(())
            }
        }
    }
}

fn is_padding(cell: PhysicalCell) -> bool {
    cell.host == 0
        && (cell.translated == Translated::WireUnit(0)
            || (cell.unicode.is_none() && cell.translated == Translated::Scalar(' ')))
}

/// Ordinary pairs still require a real SO/SI run in Open mode. Unicode-tagged
/// glyphs have their own width, even when the same member also contains EBCDIC.
fn open_fits(cells: &[PhysicalCell], ledger: &mut Ledger) -> Result<bool, DisplayError> {
    ledger.screen.charge(R::Work, cells.len())?;
    let mut shifted = false;
    for cell in cells {
        match cell.dbcs {
            DbcsRole::ShiftOut => shifted = true,
            DbcsRole::ShiftIn => shifted = false,
            DbcsRole::Lead | DbcsRole::Trail => {
                if !shifted && !matches!(cell.unicode, Some(UnicodeRole::Lead | UnicodeRole::Trail))
                {
                    return Ok(false);
                }
            }
            _ if shifted && !is_padding(*cell) => return Ok(false),
            _ => {}
        }
    }
    Ok(true)
}

fn reject(code: u8) -> Outcome {
    Outcome::Operator { code, cursor: None }
}

pub(super) fn insert(
    frame: &mut Frame,
    id: usize,
    end: usize,
    ch: char,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let field = frame.fields[id];
    let position = frame.controls.cursor;
    let value = character::classify(ch, &field, ccsid, ledger)?;
    let full_width = value.columns.count() == 2;
    match super::dbcs::either_switch(field, position, full_width) {
        Ok(Some(_)) => {
            return super::dbcs::character(frame, id, end, ch, ccsid, limits, ledger)?
                .ok_or(DisplayError::InvalidFrame);
        }
        Err(code) => return Ok(reject(code)),
        Ok(None) => (),
    }
    if let Some(code) = character_gate(&field.spec, position, end, &value, ledger)? {
        return Ok(reject(code));
    }
    let wide = matches!(field.spec.dbcs, DbcsType::Only | DbcsType::Pure)
        || (field.spec.dbcs == DbcsType::Either && field.either_active);
    if wide && !full_width {
        return Ok(reject(96));
    }
    if position == end - 1 {
        return Ok(reject(
            if field.spec.ffw.requires_exit() && frame.controls.field_exited {
                24
            } else {
                18
            },
        ));
    }
    let prepared = match character::encode(value, ledger) {
        Ok(value) => value,
        Err(DisplayError::Encoding) => return Ok(Outcome::Encoding),
        Err(error) => return Err(error),
    };
    let position = if field.spec.unicode.is_some()
        && field.spec.dbcs == DbcsType::Only
        && position == field.spec.start
    {
        position + 1
    } else {
        position
    };
    rearrange(frame, id, position, Some(prepared), ledger)
}

pub(super) fn delete(
    frame: &mut Frame,
    id: usize,
    position: usize,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    if frame.fields[id].spec.ffw.bypass() {
        return Ok(reject(101));
    }
    rearrange(frame, id, position, None, ledger)
}

/// Collect source glyph addresses first, so neither a later segment nor a failed fit
/// can observe the half-mutated candidate of a previous member.
fn rearrange(
    frame: &mut Frame,
    id: usize,
    position: usize,
    insert: Option<Prepared>,
    ledger: &mut Ledger,
) -> Result<Outcome, DisplayError> {
    let chain = Chain::new(frame, id, ledger)?;
    let segments = &chain.segments[chain.current..];
    let limits = ledger.limits();
    let glyph_capacity = limits.screen.checked_add(R::Work, chain.width, 1)?;
    ledger.reserve(limits.checked_product(
        D::WorkingBytes,
        glyph_capacity,
        size_of::<Glyph>(),
    )?)?;
    ledger.reserve(limits.checked_product(
        D::WorkingBytes,
        segments.len(),
        size_of::<Member>(),
    )?)?;
    let mut glyphs = Vec::with_capacity(glyph_capacity);
    let mut members = Vec::with_capacity(segments.len());
    glyphs.extend(insert.map(Glyph::Typed));
    let from = glyph_span(frame, position, ledger)?.start;
    let mut prefix_units = 0;
    for (index, segment) in segments.iter().enumerate() {
        ledger.screen.charge(R::Work, 1)?;
        let Some(member) = Member::read(frame, segment, ledger)? else {
            return Ok(reject(18));
        };
        let start = if index == 0 { from } else { member.span.start };
        if !(member.span.start..member.span.end).contains(&start) {
            return Ok(reject(101));
        }
        // A host write may have placed meaningful values outside the editable width.
        // Those values must survive a proposed width expansion, so leave the edit pending.
        ledger
            .screen
            .charge(R::Work, member.writable_end - member.span.end)?;
        if frame.cells[member.span.end..member.writable_end]
            .iter()
            .copied()
            .any(|cell| !is_padding(cell))
        {
            return Ok(Outcome::ReturnCapacity);
        }
        let mut at = member.span.start;
        while at < member.span.end {
            let Some(glyph) = Glyph::read(frame, at, member.span.end, ledger)? else {
                return Ok(reject(18));
            };
            if at < start {
                prefix_units += glyph.units();
            } else if insert.is_some() || index != 0 || at != start {
                glyphs.push(glyph);
            }
            at += glyph.width();
        }
        members.push(member);
    }
    while glyphs.last().is_some_and(|glyph| glyph.padding()) {
        glyphs.pop();
    }

    let mut buffer = chain.buffer(frame, ledger)?;
    let mut remaining = glyphs.as_slice();
    let mut typed = None;
    for (index, (segment, member)) in segments.iter().zip(members).enumerate() {
        let start = if index == 0 { from } else { member.span.start };
        let logical = |at| segment.base + at - segment.physical.start;
        buffer.clear(logical(start), logical(member.span.end), ledger)?;
        let basic = if index == 0 { prefix_units } else { 0 };
        let Some(mut units) = member.units.unwrap_or(usize::MAX).checked_sub(basic) else {
            return Ok(Outcome::ReturnCapacity);
        };
        let mut target = start;
        while let Some((&glyph, rest)) = remaining.split_first() {
            let width = if member.wide && glyph.padding() {
                2
            } else {
                glyph.width()
            };
            if target + width > member.writable_end
                || glyph.units() > units
                || (member.wide && !width.is_multiple_of(2))
            {
                break;
            }
            glyph.write(frame, &mut buffer, logical(target), width, ledger)?;
            target += width;
            units -= glyph.units();
            if matches!(glyph, Glyph::Typed(_)) {
                typed = Some((index, target));
            }
            remaining = rest;
        }
        if member.wide && target < member.span.end {
            let padding = &mut buffer.cells[logical(target)..logical(member.span.end)];
            ledger.screen.charge(R::Work, padding.len())?;
            for pair in padding.as_chunks_mut::<2>().0 {
                pair[0].dbcs = DbcsRole::Lead;
                pair[1].dbcs = DbcsRole::Trail;
            }
        }
        let changed = &buffer.cells[segment.logical()];
        let spec = frame.fields[segment.id].spec;
        if spec.dbcs == DbcsType::Open
            && (!super::wrap::complete_segment(changed, ledger)? || !open_fits(changed, ledger)?)
        {
            return Ok(reject(18));
        }
        if spec.unicode.is_some() {
            let width = effective_input_len_from(
                &spec,
                |at| changed.get(at - spec.start).map(|cell| cell.translated),
                ledger,
            )?;
            let valid_end = spec.start + width;
            if target > valid_end {
                ledger.screen.charge(R::Work, target - valid_end)?;
                if !changed[width..target - spec.start]
                    .iter()
                    .copied()
                    .all(is_padding)
                {
                    return Ok(Outcome::ReturnCapacity);
                }
            }
        }
    }
    if !remaining.is_empty() {
        return Ok(reject(18));
    }
    let mut cursor = from;
    let mut completed = false;
    if let Some((index, next)) = typed {
        let segment = &segments[index];
        let spec = frame.fields[segment.id].spec;
        let cells = &buffer.cells[segment.logical()];
        let extent = effective_input_len_from(
            &spec,
            |at| cells.get(at - spec.start).map(|cell| cell.translated),
            ledger,
        )?;
        let end = spec.start + extent;
        if next < end {
            cursor = next;
        } else if spec.unicode.is_none()
            && let Some(successor) = segments.get(index + 1)
        {
            cursor = successor.physical.start;
        } else {
            cursor = end - 1;
            completed = index == 0;
        }
    }
    chain.commit(frame, buffer, cursor, completed, ledger)
}
