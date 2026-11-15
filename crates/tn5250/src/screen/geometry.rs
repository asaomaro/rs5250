//! Checked physical coordinates do not use Unicode or wire declaration dimensions.
use super::{
    error::{ScreenError, ScreenResource},
    limits::ScreenLimits,
};

/// Positive dimensions and their checked product remain immutable after construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    rows: usize,
    cols: usize,
    len: usize,
}
impl Geometry {
    /// Validate before a future model allocates cell storage.
    pub fn new(rows: usize, cols: usize, limits: &ScreenLimits) -> Result<Self, ScreenError> {
        if rows == 0 || cols == 0 {
            return Err(ScreenError::InvalidGeometry);
        }
        let len = limits.checked_product(ScreenResource::Cells, rows, cols)?;
        Ok(Self { rows, cols, len })
    }
    /// Return physical row count, independent of semantic text length.
    pub const fn rows(&self) -> usize {
        self.rows
    }
    /// Return physical columns per row.
    pub const fn cols(&self) -> usize {
        self.cols
    }
    /// Return the validated physical cell count.
    pub const fn len(&self) -> usize {
        self.len
    }
    /// Construction requires positive dimensions, so an accepted geometry is never empty.
    pub const fn is_empty(&self) -> bool {
        false
    }
    /// Convert only in-range zero-based coordinates; the validated product bounds arithmetic.
    pub fn position(&self, row: usize, col: usize) -> Result<usize, ScreenError> {
        if row >= self.rows || col >= self.cols {
            return Err(ScreenError::InvalidPosition);
        }
        Ok(row * self.cols + col)
    }
    /// Convert a physical position without accepting the exclusive end as a cell.
    pub fn row_col(&self, position: usize) -> Result<(usize, usize), ScreenError> {
        self.validate(position)?;
        Ok((position / self.cols, position % self.cols))
    }
    /// Explicit one-cell wrap avoids accidental wrapping in ordinary positional APIs.
    pub fn forward(&self, position: usize) -> Result<usize, ScreenError> {
        self.validate(position)?;
        Ok(if position == self.len - 1 {
            0
        } else {
            position + 1
        })
    }
    /// Backward wrap handles cell zero without usize subtraction underflow.
    pub fn backward(&self, position: usize) -> Result<usize, ScreenError> {
        self.validate(position)?;
        Ok(if position == 0 {
            self.len - 1
        } else {
            position - 1
        })
    }
    /// Keep all position consumers on the same exclusive upper bound.
    fn validate(&self, position: usize) -> Result<(), ScreenError> {
        if position < self.len {
            Ok(())
        } else {
            Err(ScreenError::InvalidPosition)
        }
    }
}
