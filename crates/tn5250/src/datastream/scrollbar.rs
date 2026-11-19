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
    selection::SelectionScrollbar,
};

const BOUNDS: u32 = 0x1005_0112;
const SHAPE: u32 = 0x1005_0113;

#[derive(Clone, Copy)]
pub(super) struct StandaloneBar {
    pub(super) order: usize,
    pub(super) view: ScreenScrollbar,
    pub(super) mdt: bool,
    pub(super) increment: u32,
}

fn track_size(length: u32, horizontal: bool) -> u32 {
    if horizontal {
        length - if length >= 7 { 4 } else { 2 }
    } else {
        length - 2 * u32::from(length > 4)
    }
}

/// The host's range and the span available to its preceding/following controls differ (F2/F4).
pub(in crate::datastream) fn initial_thumb(
    axis: ScrollbarAxis,
    span: u8,
    total: u32,
    first: u32,
) -> (u32, u32) {
    let horizontal = axis == ScrollbarAxis::Horizontal;
    let length = u32::from(span);
    let visible = length - 2 * u32::from(horizontal);
    let track = track_size(length, horizontal);
    let scale = |value: u32| (u64::from(value) * u64::from(track) / u64::from(total)) as u32;
    let mut thumb_length = scale(visible).max(1);
    let mut slider = if first == 0 {
        1
    } else {
        scale(first).max(1) + 1
    };
    let last = u64::from(first) + u64::from(length);
    if !horizontal && last == u64::from(total) {
        thumb_length = length.saturating_sub(slider + 1);
    } else if slider + thumb_length > track && last < u64::from(total) {
        if thumb_length > 1 {
            thumb_length -= 1;
        } else {
            slider -= 1;
        }
    }
    (slider + u32::from(horizontal), thumb_length)
}

pub(in crate::datastream) fn attached_view(bar: SelectionScrollbar) -> ScreenScrollbar {
    ScreenScrollbar {
        origin: bar.origin,
        axis: ScrollbarAxis::Vertical,
        span: bar.rows,
        total: bar.total_rows,
        first: bar.rows_above,
        thumb_offset: bar.thumb_offset,
        thumb_length: bar.thumb_length,
        moves_cursor: false,
    }
}

fn read_definition(body: &[u8], origin: usize, geometry: Geometry) -> Result<ScreenScrollbar, u32> {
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
    let total = u32::from_be_bytes([*total1, *total2, *total3, *total4]);
    let first = u32::from_be_bytes([*first1, *first2, *first3, *first4]);
    let bar = standalone_view(origin, *flags, *span, total, first, geometry)?;
    let mut minors = rest;
    while let Some(&length) = minors.first() {
        let length = usize::from(length);
        if length < 2 || length > minors.len() {
            return Err(SHAPE);
        }
        minors = &minors[length..];
    }

    Ok(bar)
}

/// The saved decoder and D9/53 use the same physical layout rules.
pub(in crate::datastream) fn standalone_view(
    origin: usize,
    flags: u8,
    span: u8,
    total: u32,
    first: u32,
    geometry: Geometry,
) -> Result<ScreenScrollbar, u32> {
    let axis = if flags & 0x80 == 0 {
        ScrollbarAxis::Vertical
    } else {
        ScrollbarAxis::Horizontal
    };
    let horizontal = axis == ScrollbarAxis::Horizontal;
    let length = u32::from(span);
    let visible = length.saturating_sub(2 * u32::from(horizontal));
    if !(2..=127).contains(&visible)
        || length > 127
        || total > i32::MAX as u32
        || total < visible
        || first > total - visible
    {
        return Err(BOUNDS);
    }

    let (thumb_offset, thumb_length) = initial_thumb(axis, span, total, first);
    let bar = ScreenScrollbar {
        origin,
        axis,
        span,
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
    Ok(bar)
}

/// A valid visual rectangle can exist without a ten-cell FFT declaration (F13/F18).
pub(in crate::datastream) fn fits_fft(bar: ScreenScrollbar, geometry: Geometry) -> bool {
    bar.origin + 10 <= geometry.len()
}

pub(super) fn define(
    frame: &mut Frame,
    body: &[u8],
    ledger: &mut Ledger,
    ccsid: u32,
) -> Result<Option<u32>, DisplayError> {
    ledger.screen.charge(R::Work, body.len())?;
    let geometry = frame.geometry;
    let view = match read_definition(body, frame.controls.write_address, geometry) {
        Ok(view) => view,
        Err(sense) => return Ok(Some(sense)),
    };
    if !fits_fft(view, geometry) {
        // ACS calls draw after a failed registration. The physical fallback remains valid (F18).
        draw(frame, view, ccsid, ledger)?;
        return Ok(None);
    }
    let contains = |position| covers(view, geometry, position);
    super::window::remove_contained(frame, contains, ledger)?;
    super::selection::remove_contained(frame, contains, ledger)?;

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
    bars.push(StandaloneBar {
        order,
        view,
        mdt: false,
        increment: 0,
    });
    frame.selections.scrollbars = bars.into_boxed_slice();
    ledger.set_selections(retained);
    Ok(None)
}

pub(in crate::datastream) fn covers(bar: ScreenScrollbar, geometry: Geometry, at: usize) -> bool {
    let pitch = geometry.cols();
    let column = bar.origin % pitch;
    let width = match bar.axis {
        ScrollbarAxis::Vertical => 3,
        ScrollbarAxis::Horizontal => usize::from(bar.span),
    };
    (bar.origin..=bar.last_cell(pitch)).contains(&at)
        && (column..column + width).contains(&(at % pitch))
}

/// Narrow the active array without releasing its old ownership from the candidate budget early.
pub(super) fn retain(
    frame: &mut Frame,
    keep: impl Fn(&StandaloneBar) -> bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let old = &frame.selections.scrollbars;
    ledger.screen.charge(R::Work, old.len())?;
    let count = old.iter().filter(|entry| keep(entry)).count();
    if count == old.len() {
        return Ok(());
    }
    let bytes =
        ledger
            .limits()
            .checked_product(D::WorkingBytes, count, size_of::<StandaloneBar>())?;
    ledger.reserve(bytes)?;
    ledger.screen.charge(R::Work, old.len())?;
    let old = std::mem::take(&mut frame.selections.scrollbars);
    let mut bars = Vec::with_capacity(count);
    bars.extend(old.into_vec().into_iter().filter(keep));
    frame.selections.scrollbars = bars.into_boxed_slice();
    ledger.set_selections(frame.selection_bytes());
    Ok(())
}

pub(super) fn remove(
    frame: &mut Frame,
    body: &[u8],
    ledger: &mut Ledger,
) -> Result<Option<u32>, DisplayError> {
    if body.len() != 2 {
        return Ok(Some(super::window::LENGTH_SENSE));
    }
    let origin = frame.controls.write_address;
    ledger.screen.charge(
        R::Work,
        frame.selections.scrollbars.len() + frame.selections.fields.len(),
    )?;
    let standalone = frame
        .selections
        .scrollbars
        .iter()
        .find(|bar| bar.view.origin == origin);
    let attached = frame.selections.fields.iter_mut().find(|field| {
        field.live
            && field
                .registered_scrollbar()
                .is_some_and(|bar| bar.origin == origin)
    });
    if let Some(attached) =
        attached.filter(|entry| standalone.is_none_or(|bar| entry.order + 1 < bar.order))
    {
        attached.unregister_scrollbar();
    } else if let Some(order) = standalone.map(|bar| bar.order) {
        retain(frame, |bar| bar.order != order, ledger)?;
    }
    Ok(None)
}

pub(in crate::datastream) fn coordinate(
    bar: ScreenScrollbar,
    offset: usize,
    pitch: usize,
) -> usize {
    match bar.axis {
        ScrollbarAxis::Vertical => bar.origin + offset * pitch + 1,
        ScrollbarAxis::Horizontal => bar.origin + offset,
    }
}

/// Resolve the active click cells from the bar's flat paint extent. Wrapping paint can have no
/// corresponding hit cell where ACS's column tests exclude the wrapped positions (F3/F9).
pub(in crate::datastream) fn click_cell(
    bar: ScreenScrollbar,
    offset: usize,
    pitch: usize,
) -> Option<usize> {
    let span = usize::from(bar.span);
    if offset >= span {
        return None;
    }
    match bar.axis {
        ScrollbarAxis::Vertical if bar.origin % pitch + 1 < pitch => {
            Some(coordinate(bar, offset, pitch))
        }
        ScrollbarAxis::Horizontal
            if (1..span - 1).contains(&offset) && bar.origin % pitch + offset < pitch =>
        {
            Some(coordinate(bar, offset, pitch))
        }
        _ => None,
    }
}

/// Reverse the painted click coordinate so horizontal borders and wrapped cells retain the same hit rules.
pub(in crate::datastream) fn click_offset(
    bar: ScreenScrollbar,
    at: usize,
    pitch: usize,
) -> Option<usize> {
    let delta = at.checked_sub(bar.origin)?;
    let offset = match bar.axis {
        ScrollbarAxis::Vertical => delta / pitch,
        ScrollbarAxis::Horizontal => delta,
    };
    (click_cell(bar, offset, pitch) == Some(at)).then_some(offset)
}

pub(in crate::datastream) struct ScrollStep {
    pub(in crate::datastream) aid: u8,
    pub(in crate::datastream) amount: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Arrow(bool),
    Page(bool),
    Thumb,
}

fn part(bar: ScreenScrollbar, offset: usize) -> Part {
    let span = usize::from(bar.span);
    let horizontal = usize::from(bar.axis == ScrollbarAxis::Horizontal);
    let start = usize::from(bar.thumb_offset) - horizontal;
    let end = start + usize::from(bar.thumb_length);
    if offset == horizontal {
        Part::Arrow(false)
    } else if offset == span - 1 - horizontal {
        Part::Arrow(true)
    } else if offset < start {
        Part::Page(false)
    } else if offset >= end + horizontal {
        Part::Page(true)
    } else {
        Part::Thumb
    }
}

fn movement(axis: ScrollbarAxis, forward: bool, amount: u32) -> ScrollStep {
    let aid = match (axis, forward) {
        (ScrollbarAxis::Vertical, false) => crate::protocol::constants::aid::PAGE_UP,
        (ScrollbarAxis::Vertical, true) => crate::protocol::constants::aid::PAGE_DOWN,
        (ScrollbarAxis::Horizontal, false) => 0xd9,
        (ScrollbarAxis::Horizontal, true) => 0xda,
    };
    ScrollStep { aid, amount }
}

pub(in crate::datastream) fn click(bar: ScreenScrollbar, offset: usize) -> Option<ScrollStep> {
    let visible = u32::from(bar.span) - 2 * u32::from(bar.axis == ScrollbarAxis::Horizontal);
    let (forward, amount) = match part(bar, offset) {
        Part::Arrow(false) => (bar.first != 0).then_some((false, 1))?,
        Part::Arrow(true) => {
            (bar.first.saturating_add(visible) < bar.total).then_some((true, 1))?
        }
        Part::Page(forward) => (forward, u32::from(bar.span)),
        Part::Thumb => return None,
    };
    Some(movement(bar.axis, forward, amount))
}

pub(in crate::datastream) fn can_drag(bar: ScreenScrollbar, from: usize, pitch: usize) -> bool {
    click_cell(bar, from, pitch).is_some() && part(bar, from) == Part::Thumb
}

fn drag_end(bar: ScreenScrollbar) -> u32 {
    u32::from(bar.span) - 1 - 2 * u32::from(bar.axis == ScrollbarAxis::Horizontal)
}

fn max_slider(bar: ScreenScrollbar) -> u32 {
    drag_end(bar)
        .saturating_sub(u32::from(bar.thumb_length))
        .max(1)
}

/// A saved thumb may be the host's initial position or a physically valid drag destination.
pub(in crate::datastream) fn valid_saved_thumb(bar: ScreenScrollbar, offset: u8) -> bool {
    let margin = u32::from(bar.axis == ScrollbarAxis::Horizontal);
    offset == bar.thumb_offset
        || (1 + margin..=max_slider(bar) + margin).contains(&u32::from(offset))
}

pub(in crate::datastream) fn valid_saved_increment(bar: ScreenScrollbar, amount: u32) -> bool {
    (amount as i32).unsigned_abs() <= bar.total.max(u32::from(bar.span))
}

/// The drag direction uses the previous thumb. Its signed amount still uses the last host position
/// when another completed drag arrives before the host changes the bar (F15).
pub(in crate::datastream) fn drag(
    bar: ScreenScrollbar,
    release_at: usize,
    pitch: usize,
) -> (u8, Option<ScrollStep>) {
    let horizontal = bar.axis == ScrollbarAxis::Horizontal;
    let margin = u32::from(horizontal);
    let span = u32::from(bar.span);
    let boundary = drag_end(bar);
    let thumb_len = u32::from(bar.thumb_length);
    // ACS uses the release column even when the horizontal bar spans the row break (F20).
    let offset = if horizontal {
        (release_at % pitch).saturating_sub(bar.origin % pitch + 1)
    } else {
        (release_at / pitch).saturating_sub(bar.origin / pitch)
    };
    let target = (offset as u32).clamp(1, max_slider(bar));
    let previous = u32::from(bar.thumb_offset) - margin;
    let physical = (target + margin) as u8;
    if target == previous {
        return (physical, None);
    }
    let forward = target > previous;
    let scaled = i64::from(target) * i64::from(bar.total) / i64::from(track_size(span, horizontal));
    let first = i64::from(bar.first);
    let increment = if !forward {
        first - if target == 1 { 0 } else { scaled }
    } else if target + thumb_len == boundary {
        i64::from(bar.total) - i64::from(span) - first
    } else {
        scaled - first
    };
    let amount = if increment == 0 {
        span
    } else {
        increment as u32
    };
    (physical, Some(movement(bar.axis, forward, amount)))
}

pub(in crate::datastream) fn draw(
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
    if bar.axis == ScrollbarAxis::Vertical {
        let limits = ledger.limits();
        ledger.screen.charge(
            R::Work,
            limits
                .screen
                .checked_product(R::Work, span, 3 * frame.windows.items.len())?,
        )?;
    }
    let mut painter = Painter::new(frame, ledger, ccsid);
    match bar.axis {
        ScrollbarAxis::Vertical => {
            painter.line(start, pitch, span, 0x22)?;
            // ACS preserves the window's right attribute where the vertical bar touches it (F16).
            for row in 0..span {
                let at = start + row * pitch + 2;
                if !super::window::paint::right_border_is_covered(painter.frame, at) {
                    painter.cell(at, 0x20)?;
                }
            }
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
