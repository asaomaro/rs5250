//! Screen print reports occupancy at the presented edge, while the frame retains DDS styling.

use super::{Sink, put, word};
use crate::{
    datastream::{error::DisplayError, frame::Frame, limits::Ledger, selection::paint},
    screen::{
        error::ScreenResource as R,
        grid::{GRID_PLACEMENTS, GridCell, GridDirection},
    },
};

const HORIZONTAL: u8 = 0x80;
const VERTICAL: u8 = 0x40;
const MAX_COLUMNS: usize = 132;

#[derive(Default)]
pub(super) struct Plan {
    positions: Box<[u8]>,
    columns: usize,
}

impl Plan {
    /// Merge line ownership and rendered GUI edges into one budgeted physical bitmap (screen-controls F3/F12).
    pub(super) fn prepare(frame: &Frame, ledger: &mut Ledger) -> Result<Self, DisplayError> {
        let size = frame.geometry.len();
        let columns = frame.geometry.cols();
        let grid = frame.visible_grid();
        let buttons = paint::preflight_edges(frame, ledger)?;
        let marker = frame.mouse.preflight_marker(size, ledger)?;
        if grid.is_empty() && !buttons && !marker {
            return Ok(Self::default());
        }
        if columns > MAX_COLUMNS || (!grid.is_empty() && grid.len() != size) {
            return Err(DisplayError::InvalidFrame);
        }
        ledger.reserve(size)?;
        ledger.screen.charge(R::Work, size)?;
        let work =
            ledger
                .limits()
                .screen
                .checked_product(R::Work, grid.len(), GRID_PLACEMENTS.len())?;
        ledger.screen.charge(R::Work, work)?;
        let mut positions = vec![0u8; size].into_boxed_slice();
        for (owner, cell) in grid.iter().enumerate() {
            for (side, anchored) in GRID_PLACEMENTS {
                if cell.get_stroke(side, anchored).is_some() {
                    let at = GridCell::displayed_at(side, anchored, owner, frame.geometry);
                    positions[at] |= axis(side);
                }
            }
        }
        if buttons {
            paint::visit_edges(frame, |at, side| positions[at] |= axis(side))?;
        }
        frame
            .mouse
            .visit_marker_edges(size, columns, |at, side| positions[at] |= axis(side))?;
        Ok(Self { positions, columns })
    }

    pub(super) fn row(&self, index: usize, ledger: &mut Ledger) -> Result<Row, DisplayError> {
        if self.positions.is_empty() {
            return Ok(Row::empty());
        }
        let start = index * self.columns;
        let positions = self
            .positions
            .get(start..start + self.columns)
            .ok_or(DisplayError::InvalidFrame)?;
        ledger.screen.charge(R::Work, positions.len())?;
        let mut row = Row::empty();
        let mut in_run = false;
        for (index, &occupancy) in positions.iter().enumerate() {
            let col = (index + 1) as u8;
            let horizontal = occupancy & HORIZONTAL != 0;
            if in_run != horizontal {
                row.horizontal[row.horizontal_len] = col;
                row.horizontal_len += 1;
                in_run = horizontal;
            }
            if occupancy & VERTICAL != 0 {
                row.vertical[row.vertical_len] = col;
                row.vertical_len += 1;
            }
        }
        if in_run {
            row.horizontal[row.horizontal_len] = self.columns as u8;
            row.horizontal_len += 1;
        }
        Ok(row)
    }
}

fn axis(side: GridDirection) -> u8 {
    match side {
        GridDirection::Top | GridDirection::Bottom => HORIZONTAL,
        GridDirection::Left | GridDirection::Right => VERTICAL,
    }
}

pub(super) struct Row {
    horizontal: [u8; MAX_COLUMNS],
    vertical: [u8; MAX_COLUMNS],
    horizontal_len: usize,
    vertical_len: usize,
}

impl Row {
    pub(super) const fn empty() -> Self {
        Self {
            horizontal: [0; MAX_COLUMNS],
            vertical: [0; MAX_COLUMNS],
            horizontal_len: 0,
            vertical_len: 0,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.horizontal_len == 0 && self.vertical_len == 0
    }

    /// Include the physical row header and its exact line bytes before the text or NLS.
    pub(super) fn emit(
        &self,
        sink: &mut impl Sink,
        index: usize,
        text_len: usize,
        ledger: &mut Ledger,
    ) -> Result<(), DisplayError> {
        const HEADER: usize = 6;
        let horizontal = &self.horizontal[..self.horizontal_len];
        let vertical = &self.vertical[..self.vertical_len];
        let mut len = 0;
        for values in [horizontal, vertical] {
            if !values.is_empty() {
                len += HEADER + values.len();
            }
        }
        put(
            sink,
            u8::try_from(index).map_err(|_| DisplayError::ReplyCapacity)?,
            ledger,
        )?;
        word(sink, text_len + len, ledger)?;
        word(sink, len, ledger)?;
        for (kind, values) in [(HORIZONTAL, horizontal), (VERTICAL, vertical)] {
            if values.is_empty() {
                continue;
            }
            // The length is an unsigned byte; a 132-column row can use all its entries (screen-controls F4).
            let length = u8::try_from(values.len() + 4).map_err(|_| DisplayError::ReplyCapacity)?;
            for byte in [0x2b, 0xfd, length, 0, 0, kind].iter().chain(values) {
                put(sink, *byte, ledger)?;
            }
        }
        Ok(())
    }
}
