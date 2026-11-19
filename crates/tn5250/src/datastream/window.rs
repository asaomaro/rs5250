//! WDSF window ownership follows the measured flat extent and separate active pointer (D1–D2).

use super::{
    error::{DisplayError, DisplayResource as D},
    frame::Frame,
    limits::{DisplayLimits, Ledger},
};
use crate::screen::{
    error::ScreenResource as R,
    geometry::Geometry,
    window::{Window, WindowLabel, WindowSet},
};

pub(super) mod paint;

pub(super) const LENGTH_SENSE: u32 = 0x1005_0110;
const BOUNDS_SENSE: u32 = 0x1005_0112;
const SHAPE_SENSE: u32 = 0x1005_0113;

const DEFAULT_BORDER: [u16; 10] = [58, 3147, 4939, 2891, 4730, 4218, 2682, 4427, 3450, 32];

struct LabelWrite<'a> {
    start: usize,
    attribute: u8,
    text: &'a [u8],
}

struct Definition<'a> {
    window: Window,
    title: Option<LabelWrite<'a>>,
    footer: Option<LabelWrite<'a>>,
}

fn parse(origin: usize, geometry: Geometry, body: &[u8]) -> Result<Definition<'_>, u32> {
    let [flags, _, _, depth, width, minors @ ..] = body else {
        return Err(SHAPE_SENSE);
    };
    let mut title = None;
    let mut footer = None;
    let mut window = Window {
        origin,
        width: *width,
        depth: *depth,
        cursor_restricted: flags & 0x80 != 0,
        pull_down: flags & 0x40 != 0,
        border: DEFAULT_BORDER,
        title: None,
        footer: None,
    };
    window.last_cell(geometry).map_err(|_| BOUNDS_SENSE)?;
    let mut remaining = minors;
    while let Some(&size) = remaining.first() {
        let len = usize::from(size);
        let minor = remaining
            .get(..len)
            .filter(|_| len >= 2)
            .ok_or(SHAPE_SENSE)?;
        match minor[1] {
            1 if (4..=13).contains(&len) => {
                if minor[2] & 0x80 != 0 {
                    for (default, &value) in window.border.iter_mut().zip(&minor[4..]) {
                        if value != 0 {
                            *default = u16::from(value);
                        }
                    }
                }
            }
            0x10 if len >= 7 => {
                let (is_footer, label) = label_write(window, geometry, minor);
                let extent = (!label.text.is_empty()).then_some(WindowLabel {
                    start: label.start,
                    length: label.text.len() as u16,
                });
                if is_footer {
                    window.footer = extent;
                    footer = Some(label);
                } else {
                    window.title = extent;
                    title = Some(label);
                }
            }
            1 | 0x10 => return Err(SHAPE_SENSE),
            _ => {}
        }
        remaining = &remaining[len..];
    }
    window.validate(geometry).map_err(|_| BOUNDS_SENSE)?;
    Ok(Definition {
        window,
        title,
        footer,
    })
}

fn label_write<'a>(window: Window, geometry: Geometry, minor: &'a [u8]) -> (bool, LabelWrite<'a>) {
    let flags = minor[2];
    let attribute = minor[4];
    let width = usize::from(window.width) + 2 * usize::from(attribute == 0);
    let count = (minor.len() - 6).min(width);
    let remaining = width - count;
    let padding = if flags & 0x40 != 0 {
        remaining
    } else if flags & 0x80 != 0 {
        0
    } else {
        remaining / 2
    };
    let footer = flags & 0x20 != 0;
    let row = usize::from(footer) * (usize::from(window.depth) + 1);
    let start = window.origin + row * geometry.cols() + 2 + padding + usize::from(attribute != 0);
    (
        footer,
        LabelWrite {
            start,
            attribute,
            text: &minor[6..6 + count],
        },
    )
}

pub(super) fn define(
    frame: &mut Frame,
    body: &[u8],
    limits: &DisplayLimits,
    ledger: &mut Ledger,
    ccsid: u32,
) -> Result<Option<u32>, DisplayError> {
    let geometry = frame.geometry;
    let definition = match parse(frame.controls.write_address, geometry, body) {
        Ok(definition) => definition,
        Err(sense) => return Ok(Some(sense)),
    };
    let window = definition.window;
    let last = window.last_cell(geometry)?;
    // Containment is ACS's position and column test, even where a physical edge crosses a row.
    let contains = |position| covers(window, geometry, last, position);
    super::selection::remove_contained(frame, contains, ledger)?;
    let keep =
        |old: &&Window| !(contains(old.origin) && old.last_cell(geometry).is_ok_and(contains));
    let old = &frame.windows.items;
    ledger.screen.charge(
        R::Work,
        limits.screen.checked_product(R::Work, old.len(), 2)?,
    )?;
    let retained = old.iter().filter(keep).count();
    let bytes = limits.checked_product(D::RetainedBytes, retained + 1, size_of::<Window>())?;
    ledger.check_retained_with_visuals(
        frame.physical_len(),
        frame.fields.len(),
        frame.grid_bytes(),
        bytes,
        frame.selection_bytes(),
    )?;
    ledger.reserve(bytes)?;
    let mut items = Vec::with_capacity(retained + 1);
    items.extend(old.iter().filter(keep).copied());
    items.push(window);
    frame.windows = WindowSet {
        items: items.into_boxed_slice(),
        active: Some(retained),
    };
    ledger.set_windows(bytes);
    paint::draw(frame, &definition, ccsid, limits, ledger)?;
    Ok(None)
}

fn covers(window: Window, geometry: Geometry, last: usize, at: usize) -> bool {
    let column = window.origin % geometry.cols();
    (window.origin..=last).contains(&at)
        && (column..column + usize::from(window.width) + 6).contains(&(at % geometry.cols()))
}

pub(super) fn unrestrict(frame: &mut Frame, body: &[u8]) -> Option<u32> {
    if body.len() != 2 {
        return Some(LENGTH_SENSE);
    }
    if let Some(index) = frame.windows.active {
        frame.windows.items[index].cursor_restricted = false;
    }
    None
}

pub(super) fn remove(
    frame: &mut Frame,
    body: &[u8],
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Option<u32>, DisplayError> {
    let [flag, _, _] = body else {
        return Ok(Some(LENGTH_SENSE));
    };
    let pull_down = match flag {
        0 => false,
        0x40 => true,
        _ => return Ok(None),
    };
    let old = &frame.windows.items;
    ledger.screen.charge(R::Work, old.len())?;
    let Some(index) = old.iter().position(|window| {
        window.origin == frame.controls.write_address && window.pull_down == pull_down
    }) else {
        return Ok(None);
    };
    let removed = old[index];
    let count = old.len() - 1;
    let bytes = limits.checked_product(D::WorkingBytes, count, size_of::<Window>())?;
    ledger.reserve(bytes)?;
    ledger.screen.charge(R::Work, count)?;
    let mut items = Vec::with_capacity(count);
    items.extend_from_slice(&old[..index]);
    items.extend_from_slice(&old[index + 1..]);
    let active = frame
        .windows
        .active
        .filter(|&active| active != index)
        .map(|active| active - usize::from(active > index));
    frame.windows = WindowSet {
        items: items.into_boxed_slice(),
        active,
    };
    ledger.set_windows(bytes);
    let geometry = frame.geometry;
    let last = removed.last_cell(geometry)?;
    super::selection::remove_contained(
        frame,
        |position| covers(removed, geometry, last, position),
        ledger,
    )?;
    Ok(None)
}

/// A newly defined construct retires other GUI rectangles wholly inside its bounds (ACS F14).
pub(super) fn remove_contained(
    frame: &mut Frame,
    contains: impl Fn(usize) -> bool,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let old = &frame.windows;
    let geometry = frame.geometry;
    let keep = |window: &Window| {
        !(contains(window.origin) && window.last_cell(geometry).is_ok_and(&contains))
    };
    ledger.screen.charge(R::Work, old.items.len())?;
    let count = old.items.iter().filter(|window| keep(window)).count();
    if count == old.items.len() {
        return Ok(());
    }
    let bytes = ledger
        .limits()
        .checked_product(D::WorkingBytes, count, size_of::<Window>())?;
    ledger.reserve(bytes)?;
    ledger.screen.charge(R::Work, old.items.len())?;
    let mut items = Vec::with_capacity(count);
    let mut active = None;
    for (index, window) in old.items.iter().enumerate() {
        if keep(window) {
            if old.active == Some(index) {
                active = Some(items.len());
            }
            items.push(*window);
        }
    }
    frame.windows = WindowSet {
        items: items.into_boxed_slice(),
        active,
    };
    ledger.set_windows(bytes);
    Ok(())
}

pub(super) fn clear(frame: &mut Frame, ledger: &mut Ledger) {
    frame.windows = WindowSet::default();
    ledger.set_windows(0);
}
