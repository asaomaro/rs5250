//! D9/53 uses a flat physical extent and a separate FFT admission check (scrollbar F9/F13).

use super::{
    error::{DisplayError, DisplayResource as D},
    frame::Frame,
    limits::Ledger,
    paint::Painter,
};
use crate::screen::{
    error::ScreenResource as R,
    geometry::Geometry,
    scrollbar::{ScreenScrollbar, ScrollbarAxis},
};

const BOUNDS: u32 = 0x1005_0112;
const SHAPE: u32 = 0x1005_0113;

#[derive(Clone, Copy)]
pub(super) struct StandaloneBar {
    pub(super) order: usize,
    pub(super) view: ScreenScrollbar,
}

fn read_definition(
    body: &[u8],
    origin: usize,
    geometry: Geometry,
) -> Result<Option<ScreenScrollbar>, u32> {
    let [
        flags,
        _,
        total1,
        total2,
        total3,
        total4,
        first1,
        first2,
        first3,
        first4,
        span,
        rest @ ..,
    ] = body
    else {
        return Err(SHAPE);
    };
    let axis = if flags & 0x80 == 0 {
        ScrollbarAxis::Vertical
    } else {
        ScrollbarAxis::Horizontal
    };
    let horizontal = axis == ScrollbarAxis::Horizontal;
    let total = u32::from_be_bytes([*total1, *total2, *total3, *total4]);
    let first = u32::from_be_bytes([*first1, *first2, *first3, *first4]);
    let length = u32::from(*span);
    let visible = length.saturating_sub(2 * u32::from(horizontal));
    if !(2..=127).contains(&visible)
        || length > 127
        || total > i32::MAX as u32
        || total < visible
        || first > total - visible
    {
        return Err(BOUNDS);
    }

    // ACS ENPTUIScrollBarField distinguishes draw length from logical range.
    let track = if horizontal {
        length - if length >= 7 { 4 } else { 2 }
    } else {
        length - 2 * u32::from(length > 4)
    };
    let scale = |value: u32| (u64::from(value) * u64::from(track) / u64::from(total)) as u32;
    let mut thumb_length = scale(visible).max(1);
    let mut slider = if first == 0 {
        1
    } else {
        scale(first).max(1) + 1
    };
    if !horizontal && first + length == total {
        thumb_length = length.saturating_sub(slider + 1);
    }
    if slider + thumb_length > track && first + length < total {
        if thumb_length > 1 {
            thumb_length -= 1;
        } else {
            slider -= 1;
        }
    }
    let thumb_offset = slider + u32::from(horizontal);
    let bar = ScreenScrollbar {
        origin,
        axis,
        span: *span,
        total,
        first,
        thumb_offset: u8::try_from(thumb_offset).map_err(|_| BOUNDS)?,
        thumb_length: u8::try_from(thumb_length).map_err(|_| BOUNDS)?,
        moves_cursor: flags & 0x40 != 0,
    };
    geometry
        .row_col(bar.last_cell(geometry.cols()))
        .map_err(|_| BOUNDS)?;
    if thumb_offset + thumb_length > length {
        return Err(BOUNDS);
    }
    let mut minors = rest;
    while let Some(&length) = minors.first() {
        let length = usize::from(length);
        if length < 2 || length > minors.len() {
            return Err(SHAPE);
        }
        minors = &minors[length..];
    }

    // A ten-cell FFT definition can fail even when the visual rectangle fits (F13).
    Ok((origin + 10 <= geometry.len()).then_some(bar))
}

pub(super) fn define(
    frame: &mut Frame,
    body: &[u8],
    ledger: &mut Ledger,
    ccsid: u32,
) -> Result<Option<u32>, DisplayError> {
    ledger.screen.charge(R::Work, body.len())?;
    let view = match read_definition(body, frame.controls.write_address, frame.geometry) {
        Ok(Some(view)) => view,
        Ok(None) => return Ok(None),
        Err(sense) => return Ok(Some(sense)),
    };
    let limits = ledger.limits();
    let old = &frame.selections.scrollbars;
    ledger
        .screen
        .charge(R::Work, 2 * (old.len() + frame.selections.fields.len()))?;
    let keep = |entry: &StandaloneBar| {
        entry.view.origin != view.origin
            || entry.view.axis != view.axis
            || entry.view.span != view.span
    };
    let count = old.iter().filter(|entry| keep(entry)).count() + 1;
    let fields = limits.screen.checked_add(
        R::Fields,
        frame.fields.len(),
        frame.selections.choice_fields(),
    )?;
    limits.screen.checked_add(R::Fields, fields, count)?;
    let bytes = limits.checked_product(D::RetainedBytes, count, size_of::<StandaloneBar>())?;
    let retained = limits.checked_add(D::RetainedBytes, frame.selections.choice_bytes(), bytes)?;
    ledger.check_retained_with_visuals(
        frame.physical_len(),
        frame.fields.len(),
        frame.grid_bytes(),
        frame.window_bytes(),
        retained,
    )?;
    ledger.reserve(bytes)?;
    let order = frame.next_format_order()?;
    draw(frame, view, ccsid, ledger)?;

    let old = std::mem::take(&mut frame.selections.scrollbars);
    let mut bars = Vec::with_capacity(count);
    bars.extend(old.into_vec().into_iter().filter(keep));
    bars.push(StandaloneBar { order, view });
    frame.selections.scrollbars = bars.into_boxed_slice();
    ledger.set_selections(retained);
    Ok(None)
}

fn draw(
    frame: &mut Frame,
    bar: ScreenScrollbar,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let pitch = frame.geometry.cols();
    let span = usize::from(bar.span);
    let start = bar.origin;
    let thumb = usize::from(bar.thumb_offset);
    let thumb_length = usize::from(bar.thumb_length);
    super::write::finalize(frame, ledger)?;
    let mut painter = Painter::new(frame, ledger, ccsid);
    match bar.axis {
        ScrollbarAxis::Vertical => {
            painter.line(start, pitch, span, 0x22)?;
            painter.line(start + 2, pitch, span, 0x20)?;
            painter.cell(start + 1, 0x01c1)?;
            painter.line(start + pitch + 1, pitch, span - 2, 0x1a7a)?;
            painter.line(start + thumb * pitch + 1, pitch, thumb_length, 0x195c)?;
            painter.cell(start + (span - 1) * pitch + 1, 0x02e5)?;
        }
        ScrollbarAxis::Horizontal => {
            painter.cell(start, 0x22)?;
            painter.cell(start + 1, 0x034c)?;
            painter.line(start + 2, 1, span - 4, 0x1b60)?;
            painter.line(start + thumb, 1, thumb_length, 0x1d5c)?;
            painter.cell(start + span - 2, 0x056e)?;
            painter.cell(start + span - 1, 0x20)?;
        }
    }
    painter.finish_writes()
}
