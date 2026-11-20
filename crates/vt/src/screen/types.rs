use std::fmt;

pub(super) const MAX_MARKS: usize = 8;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Color {
    #[default]
    Default,
    Indexed(u8),
    Rgb {
        red: u8,
        green: u8,
        blue: u8,
    },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Style {
    pub foreground: Color,
    pub background: Color,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub blink: bool,
    pub reverse: bool,
    pub hidden: bool,
    pub strike: bool,
}

impl Style {
    /// Erase and scroll preserve the background role. Inherited reverse or
    /// underline would otherwise paint every newly blank cell (research F4).
    pub fn erased(self) -> Self {
        Self {
            background: self.background,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Cursor {
    pub row: u16,
    pub column: u16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Width {
    #[default]
    Single,
    Wide,
    Continuation,
}

/// A public cell is already projected, including its concealment status.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct CellView<'a> {
    pub scalar: Option<char>,
    pub combining: &'a [char],
    pub width: Width,
    pub style: Style,
}

impl fmt::Debug for CellView<'_> {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("CellView")
            .field("width", &self.width)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub(super) struct Cell {
    pub(super) scalar: Option<char>,
    pub(super) combining: Option<Box<[char]>>,
    pub(super) width: Width,
    pub(super) style: Style,
}

impl Cell {
    pub(super) fn blank(style: Style) -> Self {
        Self::new(Some(' '), Width::Single, style.erased())
    }

    pub(super) fn new(scalar: Option<char>, width: Width, style: Style) -> Self {
        Self {
            scalar,
            width,
            style,
            combining: None,
        }
    }

    pub(super) fn view(&self) -> CellView<'_> {
        let (scalar, combining) = if self.style.hidden {
            (None, &[][..])
        } else {
            (self.scalar, self.combining.as_deref().unwrap_or_default())
        };
        CellView {
            scalar,
            combining,
            width: self.width,
            style: self.style,
        }
    }
}
