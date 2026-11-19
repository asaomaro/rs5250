//! Published bar positions index the same physical cells as the rest of the screen.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollbarAxis {
    Vertical,
    Horizontal,
}

/// A live independent bar. The thumb is physical and may change before the host sends a new first position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenScrollbar {
    pub origin: usize,
    pub axis: ScrollbarAxis,
    pub span: u8,
    pub total: u32,
    pub first: u32,
    pub thumb_offset: u8,
    pub thumb_length: u8,
    pub moves_cursor: bool,
}

impl ScreenScrollbar {
    pub(crate) fn last_cell(self, columns: usize) -> usize {
        match self.axis {
            ScrollbarAxis::Vertical => self.origin + (usize::from(self.span) - 1) * columns + 2,
            ScrollbarAxis::Horizontal => self.origin + usize::from(self.span) - 1,
        }
    }
}
