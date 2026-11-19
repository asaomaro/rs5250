//! Window decoration writes the existing physical plane. The public window retains font information
//! separately from the device text bytes (window research F6 and F10).

use super::{Definition, LabelWrite, covers};
use crate::{
    datastream::{
        error::{DisplayError, DisplayResource as D},
        frame::{DbcsRole, Frame, PhysicalCell, Translated},
        limits::{DisplayLimits, Ledger},
        text, write,
    },
    screen::{
        attributes::DisplayAttribute, error::ScreenResource as R, geometry::Geometry,
        window::Window,
    },
};

pub(super) fn draw(
    frame: &mut Frame,
    definition: &Definition<'_>,
    ccsid: u32,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let window = definition.window;
    let geometry = frame.geometry;
    let pitch = geometry.cols();
    let width = usize::from(window.width);
    let depth = usize::from(window.depth);
    let height = depth + 2;
    let skipped = usize::from(window.pull_down);
    let origin = window.origin;
    let bottom = origin + (depth + 1) * pitch;
    let border = window.border;
    let checks = limits
        .screen
        .checked_product(R::Work, frame.windows.items.len(), 2)?;
    let work = limits.screen.checked_product(R::Work, height, checks)?;
    ledger
        .screen
        .charge(R::Work, limits.screen.checked_add(R::Work, height, work)?)?;
    ledger.reserve(limits.checked_product(
        D::WorkingBytes,
        height,
        size_of::<DisplayAttribute>(),
    )?)?;
    write::finalize(frame, ledger)?;
    let mut old_right = Vec::with_capacity(height);
    old_right
        .extend((0..height).map(|row| frame.cells[origin + row * pitch + width + 5].attribute));

    let mut painter = Painter {
        frame,
        ledger,
        ccsid,
        extended: false,
    };
    painter.line(origin + skipped * pitch, pitch, height - skipped, border[0])?;
    for (row, attr) in old_right.into_iter().enumerate().skip(skipped) {
        let at = origin + row * pitch + width + 5;
        if !right_border_is_covered(painter.frame, at) {
            painter.cell(at, u16::from(attr.raw()))?;
        }
    }
    painter.line(origin + pitch + 2, pitch, depth, border[9])?;
    painter.line(origin + pitch + width + 3, pitch, depth, border[0])?;

    let non_display = matches!(border[0], 0x27 | 0x2f | 0x37 | 0x3f);
    let visible = |index: usize| if non_display { 0x20 } else { border[index] };
    let corner = |index: usize, font: u16| {
        let value = visible(index);
        if window.pull_down && value > 0xff {
            (value & 0xff) | font
        } else {
            value
        }
    };
    painter.cell(origin + 1, corner(1, 0x0800))?;
    if !window.pull_down {
        // The optional menu-bar line is owned by a later work (window D3).
        painter.line(origin + 2, 1, width + 2, visible(2))?;
    }
    painter.cell(origin + width + 4, corner(3, 0x0700))?;
    painter.line(origin + pitch + 1, pitch, depth, visible(4))?;
    painter.line(origin + pitch + width + 4, pitch, depth, visible(5))?;
    painter.cell(bottom + 1, visible(6))?;
    painter.line(bottom + 2, 1, width + 2, visible(7))?;
    painter.cell(bottom + width + 4, visible(8))?;
    for label in [&definition.title, &definition.footer]
        .into_iter()
        .flatten()
    {
        painter.label(label, border[0])?;
    }
    for row in 1..=depth {
        painter.line(origin + row * pitch + 3, 1, width, 0)?;
    }
    let length = window.last_cell(geometry)? - origin + 1;
    text::finish_run(
        painter.frame,
        origin,
        length,
        painter.extended,
        ccsid,
        painter.ledger,
    )?;
    erase_grid(painter.frame, window, limits, painter.ledger)
}

struct Painter<'a> {
    frame: &'a mut Frame,
    ledger: &'a mut Ledger,
    ccsid: u32,
    extended: bool,
}

impl Painter<'_> {
    fn cell(&mut self, index: usize, value: u16) -> Result<(), DisplayError> {
        self.ledger.screen.charge(R::Work, 1)?;
        let old = self.frame.physical(index)?;
        let host = (value & 0xff) as u8;
        let marker = u8::try_from(value)
            .ok()
            .and_then(|byte| DisplayAttribute::new(byte).ok());
        self.extended |=
            old.dbcs != DbcsRole::None || old.field_attribute || matches!(host, 14 | 15);
        let translated = match (marker, host) {
            (_, 0) => Translated::WireUnit(0),
            (Some(_), _) => Translated::Scalar(' '),
            _ => Translated::Scalar(text::byte_text(self.ccsid, host)?),
        };
        *self.frame.physical_mut(index)? = PhysicalCell {
            host,
            unicode: None,
            nls: None,
            dbcs: DbcsRole::None,
            translated,
            marker,
            attribute: old.attribute,
            input_mdt: false,
            field_attribute: marker.is_some(),
        };
        Ok(())
    }

    fn line(
        &mut self,
        start: usize,
        stride: usize,
        count: usize,
        value: u16,
    ) -> Result<(), DisplayError> {
        for offset in 0..count {
            self.cell(start + offset * stride, value)?;
        }
        Ok(())
    }

    fn label(&mut self, label: &LabelWrite<'_>, border: u16) -> Result<(), DisplayError> {
        if label.attribute != 0 {
            self.cell(label.start - 1, u16::from(label.attribute))?;
        }
        for (offset, &byte) in label.text.iter().enumerate() {
            self.cell(label.start + offset, u16::from(byte))?;
        }
        if label.attribute != 0 {
            self.cell(label.start + label.text.len(), border)?;
        }
        Ok(())
    }
}

fn right_border_is_covered(frame: &Frame, at: usize) -> bool {
    let geometry = frame.geometry;
    let right_attribute = |window: &Window| {
        let start = window.origin + usize::from(window.width) + 3;
        at.checked_sub(start).is_some_and(|offset| {
            offset.is_multiple_of(geometry.cols())
                && offset / geometry.cols() < usize::from(window.depth) + 2
        })
    };
    let mut containing = frame
        .windows
        .items
        .iter()
        .rev()
        .filter(|window| contains(window, geometry, at));
    if let Some(top) = containing.next()
        && containing.next().is_some()
    {
        return right_attribute(top);
    }
    frame.windows.items.iter().any(right_attribute)
}

fn contains(window: &Window, geometry: Geometry, at: usize) -> bool {
    window
        .last_cell(geometry)
        .is_ok_and(|last| covers(*window, geometry, last, at))
}

fn erase_grid(
    frame: &mut Frame,
    window: Window,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let width = usize::from(window.width) + 6;
    let depth = usize::from(window.depth) + 2;
    let pitch = frame.geometry.cols();
    frame.erase_grid_view(limits, ledger, |position| {
        position.checked_sub(window.origin).is_some_and(|offset| {
            let row = (offset / pitch).min(depth - 1);
            offset - row * pitch < width
        })
    })?;
    if !frame.grid.cells().is_empty() {
        ledger.screen.charge(
            R::Work,
            limits.screen.checked_product(R::Work, depth, width)?,
        )?;
        for row in 0..depth {
            let start = window.origin + row * pitch;
            for owner in start..start + width {
                frame.grid.clear_cell(owner);
            }
        }
        frame.grid.release_if_empty();
        ledger.set_grid(frame.grid_bytes());
    }
    Ok(())
}
