//! The VT display and history. Protocol commands act on this physical grid.

mod buffer;
mod charset;
mod modes;
mod sgr;
mod terminal;
mod types;

pub use buffer::{
    Buffer, DEFAULT_HISTORY_ROWS, Erase, InvalidHistory, MAX_HISTORY_CELLS, MAX_HISTORY_ROWS,
};
pub use modes::{Modes, MouseEncoding, MouseMode};
pub use terminal::{ApplyError, Budget, Effect, Terminal, WorkLimit};
pub use types::{CellView, Color, Cursor, Style, Width};

#[cfg(test)]
mod tests;
