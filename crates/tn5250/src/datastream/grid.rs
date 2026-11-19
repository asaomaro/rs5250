//! DDS grid orders apply to the candidate's physical cells, without moving the WTD address.

use std::ops::Range;

use super::{
    error::{DisplayError, DisplayResource},
    frame::Frame,
    limits::{DisplayLimits, Ledger},
};
use crate::screen::{
    error::ScreenResource,
    geometry::Geometry,
    grid::{GridCell, GridDirection, GridPlane, GridStroke},
};

pub(super) fn define(
    body: &[u8],
    offset: usize,
    frame: &mut Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let invalid = DisplayError::InvalidOrder { offset };
    if body.len() != 5 && body.len() < 7 {
        return Err(invalid);
    }
    if body[0] != 1 {
        return Err(invalid);
    }
    let clear_source = body[1] & 0x80 != 0;
    if clear_source && body[1] != 0x80 {
        // ACS's explicit initial flag clears the visible plane as well as the pending grid (D2).
        frame.clear_grid_view(ledger);
    } else if body.len() > 7 || clear_source || body[3] & 0x80 != 0 {
        frame.preserve_grid_view(limits, ledger)?;
    }
    let mut painter = Painter {
        frame,
        limits,
        ledger,
    };
    if clear_source {
        painter.clear_plane();
    }
    if let [_, _, _, _, _, color, style, minors @ ..] = body {
        let mut minors = minors;
        let defaults = GridStroke {
            color: *color,
            line_style: *style,
        };
        let mut minor_offset = offset + 11;
        while let Some(&len) = minors.first() {
            painter.ledger.command()?;
            let len = usize::from(len);
            let field = minors
                .get(..len)
                .filter(|_| (7..=11).contains(&len))
                .ok_or(DisplayError::InvalidOrder {
                    offset: minor_offset,
                })?;
            painter.minor(field, defaults, minor_offset)?;
            minors = &minors[len..];
            minor_offset += len;
        }
    }
    if body[3] & 0x80 != 0 {
        painter.clear_plane();
    }
    painter.release_if_empty();
    Ok(())
}

pub(super) fn clear_rectangle(
    body: &[u8],
    offset: usize,
    frame: &mut Frame,
    limits: &DisplayLimits,
    ledger: &mut Ledger,
) -> Result<(), DisplayError> {
    let [1, _, _, row, col, width, depth] = *body else {
        return Err(DisplayError::InvalidOrder { offset });
    };
    let mut painter = Painter {
        frame,
        limits,
        ledger,
    };
    let (row, col) = position(painter.frame.geometry, row, col, offset)?;
    let rows = span(
        row,
        usize::from(depth),
        painter.frame.geometry.rows(),
        offset,
    )?;
    let cols = span(
        col,
        usize::from(width),
        painter.frame.geometry.cols(),
        offset,
    )?;
    painter
        .ledger
        .screen
        .charge(ScreenResource::Work, rows.len() * cols.len())?;
    let stride = painter.frame.geometry.cols();
    painter
        .frame
        .erase_grid_view(limits, painter.ledger, |index| {
            rows.contains(&(index / stride)) && cols.contains(&(index % stride))
        })?;
    if !painter.frame.grid.cells().is_empty() {
        for row in rows {
            for col in cols.clone() {
                painter.frame.grid.clear_cell(row * stride + col);
            }
        }
        painter.release_if_empty();
    }
    Ok(())
}

struct Painter<'a> {
    frame: &'a mut Frame,
    limits: &'a DisplayLimits,
    ledger: &'a mut Ledger,
}

impl Painter<'_> {
    fn minor(
        &mut self,
        field: &[u8],
        defaults: GridStroke,
        offset: usize,
    ) -> Result<(), DisplayError> {
        use GridDirection::*;

        let direction = match field[1] {
            0 => Some(Top),
            1 => Some(Bottom),
            2 => Some(Left),
            3 => Some(Right),
            4..=7 => None,
            _ => return Err(DisplayError::InvalidOrder { offset }),
        };
        let geometry = self.frame.geometry;
        let (row, col) = position(geometry, field[3], field[4], offset)?;
        let width = usize::from(field[5]);
        let depth = usize::from(field[6]);
        let ink = (field[2] & 0x80 == 0).then(|| GridStroke {
            color: explicit_or(field.get(7), defaults.color),
            line_style: explicit_or(field.get(8), defaults.line_style),
        });
        if let Some(direction) = direction {
            let copies = positive(field.get(9), offset)?;
            let stride = positive(field.get(10), offset)?;
            // The validated byte-size operands fit usize on every supported target.
            let extent = (copies - 1) * stride + 1;
            if matches!(direction, Top | Bottom) {
                let columns = span(col, width, geometry.cols(), offset)?;
                let rows = span(row, extent, geometry.rows(), offset)?;
                for row in rows.step_by(stride) {
                    self.line(row, columns.clone(), direction, ink)?;
                }
            } else {
                let rows = span(row, depth, geometry.rows(), offset)?;
                let columns = span(col, extent, geometry.cols(), offset)?;
                for col in columns.step_by(stride) {
                    self.line(col, rows.clone(), direction, ink)?;
                }
            }
        } else {
            let rows = span(row, depth, geometry.rows(), offset)?;
            let columns = span(col, width, geometry.cols(), offset)?;
            let horizontal = if matches!(field[1], 5 | 7) {
                Some(spacing(field.get(9), depth, offset)?)
            } else {
                None
            };
            let vertical = if matches!(field[1], 6 | 7) {
                Some(spacing(field.get(10), width, offset)?)
            } else {
                None
            };
            self.line(rows.start, columns.clone(), Top, ink)?;
            self.line(rows.end - 1, columns.clone(), Bottom, ink)?;
            self.line(columns.start, rows.clone(), Left, ink)?;
            self.line(columns.end - 1, rows.clone(), Right, ink)?;
            if let Some(step) = horizontal {
                for row in (rows.start + step..rows.end).step_by(step) {
                    self.line(row, columns.clone(), Top, ink)?;
                }
            }
            if let Some(step) = vertical {
                for col in (columns.start + step..columns.end).step_by(step) {
                    self.line(col, rows.clone(), Left, ink)?;
                }
            }
        }
        Ok(())
    }

    fn line(
        &mut self,
        fixed: usize,
        varying: Range<usize>,
        direction: GridDirection,
        ink: Option<GridStroke>,
    ) -> Result<(), DisplayError> {
        self.ledger
            .screen
            .charge(ScreenResource::Work, varying.len())?;
        let geometry = self.frame.geometry;
        if self.frame.grid.cells().is_empty() {
            if ink.is_none() {
                return Ok(());
            }
            let bytes = self.limits.checked_product(
                DisplayResource::RetainedBytes,
                geometry.len(),
                size_of::<GridCell>(),
            )?;
            let retained = self.limits.checked_add(
                DisplayResource::RetainedBytes,
                bytes,
                self.frame.grid_view_bytes(),
            )?;
            self.ledger.check_retained_with_grid(
                self.frame.physical_len(),
                self.frame.fields.len(),
                retained,
            )?;
            self.ledger.reserve(bytes)?;
            self.ledger
                .screen
                .charge(ScreenResource::Work, geometry.len())?;
            self.frame.grid = GridPlane::new(geometry.len());
            self.ledger.set_grid(retained);
        }
        let stride = geometry.cols();
        for variable in varying {
            let index = match direction {
                GridDirection::Top | GridDirection::Bottom => fixed * stride + variable,
                GridDirection::Left | GridDirection::Right => variable * stride + fixed,
            };
            self.frame.grid.stroke(index, direction, ink);
        }
        Ok(())
    }

    fn clear_plane(&mut self) {
        self.frame.grid = GridPlane::default();
        self.ledger.set_grid(self.frame.grid_bytes());
    }

    fn release_if_empty(&mut self) {
        self.frame.grid.release_if_empty();
        self.ledger.set_grid(self.frame.grid_bytes());
    }
}

fn explicit_or(value: Option<&u8>, default: u8) -> u8 {
    match value.copied() {
        None | Some(0xff) => default,
        Some(value) => value,
    }
}

fn positive(value: Option<&u8>, offset: usize) -> Result<usize, DisplayError> {
    match value.copied() {
        Some(0) => Err(DisplayError::InvalidOrder { offset }),
        value => Ok(usize::from(value.unwrap_or(1))),
    }
}

fn spacing(value: Option<&u8>, extent: usize, offset: usize) -> Result<usize, DisplayError> {
    let step = positive(value, offset)?;
    if step > extent {
        return Err(DisplayError::InvalidOrder { offset });
    }
    Ok(step)
}

fn position(
    geometry: Geometry,
    row: u8,
    col: u8,
    offset: usize,
) -> Result<(usize, usize), DisplayError> {
    let invalid = DisplayError::InvalidAddress { offset };
    let row = usize::from(row.checked_sub(1).ok_or(invalid)?);
    let col = usize::from(col.checked_sub(1).ok_or(invalid)?);
    geometry.position(row, col).map_err(|_| invalid)?;
    Ok((row, col))
}

fn span(
    start: usize,
    extent: usize,
    limit: usize,
    offset: usize,
) -> Result<Range<usize>, DisplayError> {
    let end = start
        .checked_add(extent)
        .filter(|end| extent != 0 && *end <= limit)
        .ok_or(DisplayError::InvalidAddress { offset })?;
    Ok(start..end)
}

#[cfg(test)]
mod tests;
