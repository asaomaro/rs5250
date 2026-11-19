//! Published bar positions index the same physical cells as the rest of the screen.

use super::selection::SelectionScrollbar;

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

/// A visible part of the painted physical screen, independent of hit testing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollbarPaint {
    Previous,
    Track,
    Thumb,
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollbarGlyph {
    pub axis: ScrollbarAxis,
    pub paint: ScrollbarPaint,
}

impl ScrollbarGlyph {
    pub(crate) fn tag(self) -> u8 {
        let direction = u8::from(self.axis == ScrollbarAxis::Horizontal) * 4;
        direction
            + match self.paint {
                ScrollbarPaint::Previous => 1,
                ScrollbarPaint::Track => 2,
                ScrollbarPaint::Thumb => 3,
                ScrollbarPaint::Next => 4,
            }
    }

    pub(crate) fn from_tag(tag: u8) -> Option<Self> {
        if !(1..=8).contains(&tag) {
            return None;
        }
        Some(Self {
            axis: if tag <= 4 {
                ScrollbarAxis::Vertical
            } else {
                ScrollbarAxis::Horizontal
            },
            paint: match (tag - 1) % 4 {
                0 => ScrollbarPaint::Previous,
                1 => ScrollbarPaint::Track,
                2 => ScrollbarPaint::Thumb,
                _ => ScrollbarPaint::Next,
            },
        })
    }
}

impl ScrollbarPaint {
    /// These are the glyphs written by the physical bar painter before SBCS conversion.
    pub(crate) fn wire(self, axis: ScrollbarAxis) -> u16 {
        match (axis, self) {
            (ScrollbarAxis::Vertical, Self::Previous) => 0x01c1,
            (ScrollbarAxis::Vertical, Self::Track) => 0x1a7a,
            (ScrollbarAxis::Vertical, Self::Thumb) => 0x195c,
            (ScrollbarAxis::Vertical, Self::Next) => 0x02e5,
            (ScrollbarAxis::Horizontal, Self::Previous) => 0x034c,
            (ScrollbarAxis::Horizontal, Self::Track) => 0x1b60,
            (ScrollbarAxis::Horizontal, Self::Thumb) => 0x1d5c,
            (ScrollbarAxis::Horizontal, Self::Next) => 0x056e,
        }
    }
}

/// The physical cell for an offset, even when the underlying bar is currently unpainted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollbarCell {
    pub at: usize,
    pub can_click: bool,
    pub can_drag: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScrollbarPart {
    Arrow(bool),
    Page(bool),
    Thumb,
}

impl From<SelectionScrollbar> for ScreenScrollbar {
    fn from(bar: SelectionScrollbar) -> Self {
        Self {
            origin: bar.origin,
            axis: ScrollbarAxis::Vertical,
            span: bar.rows,
            total: bar.total_rows,
            first: bar.rows_above,
            thumb_offset: bar.thumb_offset,
            thumb_length: bar.thumb_length,
            moves_cursor: false,
        }
    }
}

impl ScreenScrollbar {
    pub(crate) fn last_cell(self, columns: usize) -> usize {
        match self.axis {
            ScrollbarAxis::Vertical => self.origin + (usize::from(self.span) - 1) * columns + 2,
            ScrollbarAxis::Horizontal => self.origin + usize::from(self.span) - 1,
        }
    }

    pub(crate) fn coordinate(self, offset: usize, columns: usize) -> Option<usize> {
        let delta = match self.axis {
            ScrollbarAxis::Vertical => offset.checked_mul(columns)?.checked_add(1)?,
            ScrollbarAxis::Horizontal => offset,
        };
        self.origin.checked_add(delta)
    }

    /// Wrapped portions remain valid drag destinations even when ACS excludes them from clicks.
    pub(crate) fn click_cell(self, offset: usize, columns: usize) -> Option<usize> {
        let span = usize::from(self.span);
        let col = self.origin % columns;
        if offset >= span {
            return None;
        }
        match self.axis {
            ScrollbarAxis::Vertical if col + 1 < columns => self.coordinate(offset, columns),
            ScrollbarAxis::Horizontal
                if (1..span - 1).contains(&offset) && col + offset < columns =>
            {
                self.coordinate(offset, columns)
            }
            _ => None,
        }
    }

    pub(crate) fn part(self, offset: usize) -> ScrollbarPart {
        let margin = usize::from(self.axis == ScrollbarAxis::Horizontal);
        let start = usize::from(self.thumb_offset).saturating_sub(margin);
        let end = start + usize::from(self.thumb_length);
        if offset == margin {
            ScrollbarPart::Arrow(false)
        } else if offset == usize::from(self.span).saturating_sub(1 + margin) {
            ScrollbarPart::Arrow(true)
        } else if offset < start {
            ScrollbarPart::Page(false)
        } else if offset >= end + margin {
            ScrollbarPart::Page(true)
        } else {
            ScrollbarPart::Thumb
        }
    }
}
