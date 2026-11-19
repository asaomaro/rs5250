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

pub(super) const LENGTH_SENSE: u32 = 0x1005_0110;
const BOUNDS_SENSE: u32 = 0x1005_0112;
const SHAPE_SENSE: u32 = 0x1005_0113;

const DEFAULT_BORDER: [u16; 10] = [58, 3147, 4939, 2891, 4730, 4218, 2682, 4427, 3450, 32];

fn parse(origin: usize, geometry: Geometry, body: &[u8]) -> Result<Window, u32> {
    let [flags, _, _, depth, width, minors @ ..] = body else {
        return Err(SHAPE_SENSE);
    };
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
            0x10 if len >= 7 => set_label(&mut window, geometry, minor),
            1 | 0x10 => return Err(SHAPE_SENSE),
            _ => {}
        }
        remaining = &remaining[len..];
    }
    window.validate(geometry).map_err(|_| BOUNDS_SENSE)?;
    Ok(window)
}

fn set_label(window: &mut Window, geometry: Geometry, minor: &[u8]) {
    let flags = minor[2];
    let attribute = minor[4] != 0;
    let width = usize::from(window.width) + 2 * usize::from(!attribute);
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
    let start = window.origin + row * geometry.cols() + 2 + padding + usize::from(attribute);
    // A zero-width attributed label has no physical text extent.
    let label = (count != 0).then_some(WindowLabel {
        start,
        length: count as u16,
    });
    if footer {
        window.footer = label;
    } else {
        window.title = label;
    }
}

pub(super) fn define(
    frame: &mut Frame,
    body: &[u8],
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<Option<u32>, DisplayError> {
    let geometry = frame.geometry;
    let window = match parse(frame.controls.write_address, geometry, body) {
        Ok(window) => window,
        Err(sense) => return Ok(Some(sense)),
    };
    let last = window.last_cell(geometry)?;
    let column = window.origin % geometry.cols();
    // Containment is ACS's position and column test, even where a physical edge crosses a row.
    let contains = |position: usize| {
        (window.origin..=last).contains(&position)
            && (column..column + usize::from(window.width) + 6)
                .contains(&(position % geometry.cols()))
    };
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
    Ok(None)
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
    Ok(None)
}

pub(super) fn clear(frame: &mut Frame, ledger: &mut Ledger) {
    frame.windows = WindowSet::default();
    ledger.set_windows(0);
}
