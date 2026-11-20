//! The VT display and history. Protocol commands act on this physical grid.

mod buffer;
mod types;

pub use buffer::{
    Buffer, DEFAULT_HISTORY_ROWS, Erase, InvalidHistory, MAX_HISTORY_CELLS, MAX_HISTORY_ROWS,
};
pub use types::{CellView, Color, Cursor, Style, Width};

#[cfg(test)]
mod tests;
