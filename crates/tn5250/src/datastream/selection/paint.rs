//! Selection glyphs use physical host cells. Label text stays in the frame's existing masking path.

use super::{SelectionField, SelectionKind, SelectionScrollbar, wire};
use crate::{
    datastream::{error::DisplayError, frame::Frame, limits::Ledger, paint::Painter, write},
    screen::{
        error::ScreenResource as R,
        geometry::Geometry,
        grid::GridDirection as Edge,
        scrollbar::{ScrollbarAxis, ScrollbarGlyph, ScrollbarPaint},
        selection::ScreenChoice,
    },
};

fn definition(
    field: &SelectionField,
    geometry: Geometry,
) -> Result<wire::Definition<'_>, DisplayError> {
    wire::Definition::parse(&field.operands, field.origin, geometry)
        .ok()
        .flatten()
        .ok_or(DisplayError::InvalidFrame)
}

fn attrs(field: &SelectionField, device: u8) -> [u8; 8] {
    let marker = device == 0
        && matches!(
            field.kind,
            SelectionKind::SingleChoice | SelectionKind::MultipleChoice
        );
    [
        0x21,
        if marker { 0x21 } else { 0x23 },
        0x3b,
        0x20,
        if marker { 0x20 } else { 0x22 },
        0x3a,
        0x20,
        0x20,
    ]
}

pub(in crate::datastream) fn draw(
    frame: &mut Frame,
    field: &SelectionField,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let geometry = frame.geometry;
    let definition = definition(field, geometry)?;
    let mut attrs = attrs(field, definition.device);
    let mut slots = field.choices.iter().flatten().peekable();
    let mut menu_line = None;
    let mut last_start = field.origin;
    ledger.screen.charge(R::Work, field.operands.len())?;
    write::finalize(frame, ledger)?;
    let mut painter = Painter::new(frame, ledger, ccsid);
    for part in definition.parts() {
        let part = part.map_err(|_| DisplayError::InvalidFrame)?;
        match part[1] {
            1 if part[2] & 0x80 != 0 => {
                for (attribute, &value) in attrs.iter_mut().zip(part[4..].iter().step_by(2)) {
                    if value != 0 {
                        *attribute = value;
                    }
                }
            }
            9 if field.kind == SelectionKind::MenuBar => menu_line = Some(part),
            _ => {}
        }
        let Some(choice) = definition
            .choice(part)
            .map_err(|_| DisplayError::InvalidFrame)?
        else {
            continue;
        };
        let slot = slots.next().ok_or(DisplayError::InvalidFrame)?;
        draw_choice(
            &mut painter,
            slot,
            field.kind,
            definition.device,
            attrs,
            choice.text,
        )?;
        let follows_on_row = slots
            .peek()
            .is_some_and(|next| next.origin / geometry.cols() == slot.origin / geometry.cols());
        let overlap =
            field.kind == SelectionKind::PushButtons && matches!(definition.device, 0x40 | 0x50);
        if field.kind == SelectionKind::MenuBar || (follows_on_row && !overlap) {
            let pad = slot.text_start + usize::from(slot.text_length) + 1;
            for offset in 0..definition.padding {
                painter.data(pad + offset, 0)?;
            }
        }
        last_start = slot.origin;
    }
    if slots.next().is_some() {
        return Err(DisplayError::InvalidFrame);
    }
    if let Some(line) = menu_line {
        let row = (last_start - field.origin) / geometry.cols() + 1;
        draw_menu_line(&mut painter, row * geometry.cols(), line)?;
    }
    if let Some(scrollbar) = field.registered_scrollbar() {
        draw_scrollbar(&mut painter, scrollbar, geometry.cols())?;
    }
    painter.finish_writes()
}

fn draw_choice(
    painter: &mut Painter<'_>,
    slot: &ScreenChoice,
    kind: SelectionKind,
    device: u8,
    attributes: [u8; 8],
    text: &[u8],
) -> Result<(), DisplayError> {
    let cursor = painter.frame.controls.cursor;
    let end = slot.text_start + usize::from(slot.text_length);
    let focused = (slot.origin..end).contains(&cursor);
    let state = if slot.selected {
        1
    } else if slot.available {
        0
    } else {
        2
    };
    let attribute = attributes[state + 3 * usize::from(!focused)];
    painter.cell(slot.origin, u16::from(attribute))?;
    if device == 0
        && slot.available
        && matches!(
            kind,
            SelectionKind::SingleChoice | SelectionKind::MultipleChoice
        )
    {
        painter.cell(slot.origin - 2, u16::from(attributes[6]))?;
        let glyph = match (kind, slot.selected) {
            (SelectionKind::MultipleChoice, true) => 0x1561,
            (SelectionKind::MultipleChoice, false) => 0x1440,
            (_, true) => 0x1761,
            (_, false) => 0x164b,
        };
        painter.cell(slot.origin - 1, glyph)?;
    }
    let padded = kind == SelectionKind::PushButtons && device != 0x60;
    for index in slot.text_start..end {
        let offset = index - slot.text_start;
        let content = if padded {
            offset.checked_sub(1).filter(|_| index + 1 < end)
        } else {
            Some(offset)
        };
        let host = content
            .and_then(|offset| text.get(offset))
            .copied()
            .unwrap_or(0x40);
        painter.data(index, host)?;
    }
    if !painter.frame.physical(end)?.field_attribute {
        painter.cell(end, 0x20)?;
    }
    Ok(())
}

fn draw_menu_line(
    painter: &mut Painter<'_>,
    row_origin: usize,
    part: &[u8],
) -> Result<(), DisplayError> {
    let mut first = row_origin + usize::from(part[3] - 1);
    let mut last = row_origin + usize::from(part[4] - 1);
    if part[2] & 0x40 == 0 {
        let attribute = part
            .get(6)
            .copied()
            .filter(|&byte| byte != 0)
            .unwrap_or(0x3a);
        painter.cell(first, u16::from(attribute))?;
        painter.cell(last, 0x20)?;
        first += 1;
        last = last.saturating_sub(1);
    }
    let glyph = part
        .get(7)
        .copied()
        .filter(|&byte| byte != 0 && part[2] & 0x80 != 0);
    for index in first..=last {
        painter.cell(index, glyph.map_or(0x114b, u16::from))?;
    }
    Ok(())
}

/// A drag updates the bar alone, even if the host has overwritten a neighboring choice label.
pub(in crate::datastream) fn redraw_scrollbar(
    frame: &mut Frame,
    bar: SelectionScrollbar,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let pitch = frame.geometry.cols();
    write::finalize(frame, ledger)?;
    let mut painter = Painter::new(frame, ledger, ccsid);
    draw_scrollbar(&mut painter, bar, pitch)?;
    painter.finish_writes()
}

fn draw_scrollbar(
    painter: &mut Painter<'_>,
    bar: SelectionScrollbar,
    pitch: usize,
) -> Result<(), DisplayError> {
    let rows = usize::from(bar.rows);
    let start = usize::from(bar.thumb_offset);
    let size = usize::from(bar.thumb_length);
    for row in 0..rows {
        let origin = bar.origin + row * pitch;
        painter.cell(origin, 0x22)?;
        let paint = if row + 1 == rows {
            ScrollbarPaint::Next
        } else if row == 0 {
            ScrollbarPaint::Previous
        } else if (start..start + size).contains(&row) {
            ScrollbarPaint::Thumb
        } else {
            ScrollbarPaint::Track
        };
        painter.scrollbar(
            origin + 1,
            1,
            1,
            ScrollbarGlyph {
                axis: ScrollbarAxis::Vertical,
                paint,
            },
        )?;
        if !painter.frame.physical(origin + 2)?.field_attribute {
            painter.cell(origin + 2, 0x20)?;
        }
    }
    Ok(())
}

fn visit_button_boxes(
    frame: &Frame,
    mut visit: impl FnMut(&ScreenChoice) -> Result<(), DisplayError>,
) -> Result<(), DisplayError> {
    for field in frame
        .selections
        .fields
        .iter()
        .filter(|field| boxes_visible(field))
    {
        let definition = definition(field, frame.geometry)?;
        let mut slots = field.choices.iter().flatten();
        for part in definition.parts() {
            let part = part.map_err(|_| DisplayError::InvalidFrame)?;
            let Some(choice) = definition
                .choice(part)
                .map_err(|_| DisplayError::InvalidFrame)?
            else {
                continue;
            };
            let slot = slots.next().ok_or(DisplayError::InvalidFrame)?;
            if choice.outline && slot.text_length != 0 {
                visit(slot)?;
            }
        }
        if slots.next().is_some() {
            return Err(DisplayError::InvalidFrame);
        }
    }
    Ok(())
}

fn boxes_visible(field: &SelectionField) -> bool {
    field.kind == SelectionKind::PushButtons && (field.live || field.retain_button_edges)
}

/// Derived button edges do not replace an explicit DDS stroke or become a second retained plane.
pub(in crate::datastream) fn preflight_edges(
    frame: &Frame,
    ledger: &mut Ledger,
) -> Result<bool, DisplayError> {
    let limits = ledger.limits();
    let headers = limits
        .screen
        .checked_product(R::Work, frame.selections.fields.len(), 3)?;
    ledger.screen.charge(R::Work, headers)?;
    for field in frame
        .selections
        .fields
        .iter()
        .filter(|field| boxes_visible(field))
    {
        let copy_work = limits
            .screen
            .checked_product(R::Work, field.operands.len(), 2)?;
        ledger.screen.charge(R::Work, copy_work)?;
    }
    let mut any = false;
    visit_button_boxes(frame, |slot| {
        let width = usize::from(slot.text_length);
        let end = slot
            .text_start
            .checked_add(width)
            .ok_or(DisplayError::InvalidFrame)?;
        frame.geometry.row_col(end)?;
        ledger.screen.charge(R::Work, width * 2 + 2)?;
        any = true;
        Ok(())
    })?;
    Ok(any)
}

pub(in crate::datastream) fn visit_edges(
    frame: &Frame,
    mut emit: impl FnMut(usize, Edge),
) -> Result<(), DisplayError> {
    visit_button_boxes(frame, |slot| {
        let start = slot.text_start;
        let end = start + usize::from(slot.text_length);
        emit(start, Edge::Left);
        emit(end, Edge::Right);
        for at in start..end {
            emit(at, Edge::Top);
            emit(at, Edge::Bottom);
        }
        Ok(())
    })
}
