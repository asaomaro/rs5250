//! Window positions and labels are physical cell metadata. Text uses the screen's existing mask.

use super::{error::ScreenError, geometry::Geometry};

/// A label occupies a sequence of physical cells on the window's top or bottom edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowLabel {
    pub start: usize,
    pub length: u16,
}

/// The host-declared window and its decoration, without a second copy of screen text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub origin: usize,
    pub width: u8,
    pub depth: u8,
    pub cursor_restricted: bool,
    pub pull_down: bool,
    /// Outer attribute, border glyphs in row order, and inner attribute.
    pub border: [u16; 10],
    pub title: Option<WindowLabel>,
    pub footer: Option<WindowLabel>,
}

impl Window {
    /// Include the surrounding attributes and frame in the flat, row-strided extent.
    pub fn last_cell(self, geometry: Geometry) -> Result<usize, ScreenError> {
        let last = (usize::from(self.depth) + 1)
            .checked_mul(geometry.cols())
            .and_then(|offset| self.origin.checked_add(offset))
            .and_then(|base| base.checked_add(usize::from(self.width) + 5))
            .ok_or(ScreenError::InvalidPosition)?;
        geometry.row_col(last)?;
        Ok(last)
    }

    /// The label range must occupy the window's declared edge and stay within its physical span.
    pub fn validate(self, geometry: Geometry) -> Result<(), ScreenError> {
        let last = self.last_cell(geometry)?;
        let footer = last - usize::from(self.width) - 5;
        for (label, origin) in [(self.title, self.origin), (self.footer, footer)] {
            if let Some(label) = label {
                let span = usize::from(self.width) + 2;
                let offset = label
                    .start
                    .checked_sub(origin + 2)
                    .ok_or(ScreenError::InvalidPosition)?;
                let length = usize::from(label.length);
                if length == 0 || offset > span || length > span - offset {
                    return Err(ScreenError::InvalidPosition);
                }
            }
        }
        Ok(())
    }
}

/// A current reference is independent of creation order, including after a removal.
#[derive(Default, Clone)]
pub(crate) struct WindowSet {
    pub(crate) items: Box<[Window]>,
    pub(crate) active: Option<usize>,
}

impl WindowSet {
    pub(crate) fn validate(&self, geometry: Geometry) -> Result<(), ScreenError> {
        if self.active.is_some_and(|index| index >= self.items.len()) {
            return Err(ScreenError::InvalidModel);
        }
        for window in &self.items {
            window.validate(geometry)?;
        }
        Ok(())
    }
}
