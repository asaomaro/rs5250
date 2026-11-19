//! Extended selection metadata refers to masked screen cells for its text (selection D2).

/// How the host presents this selection field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionKind {
    SingleChoice,
    MultipleChoice,
    MenuBar,
    PushButtons,
}

/// A choice's text is read from the public screen at `text_start` and `text_length`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenChoice {
    pub origin: usize,
    pub text_start: usize,
    pub text_length: u16,
    pub available: bool,
    pub cursorable: bool,
    pub selected: bool,
}

/// Host geometry and range for a vertical scrollbar owned by a selection field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionScrollbar {
    pub origin: usize,
    pub rows: u8,
    pub total_rows: u32,
    pub rows_above: u32,
    pub thumb_offset: u8,
    pub thumb_length: u8,
}

/// A live selection field in declaration order, with displayable choices in their public order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenSelection {
    pub origin: usize,
    pub kind: SelectionKind,
    pub choices: Box<[ScreenChoice]>,
    pub scrollbar: Option<SelectionScrollbar>,
}

/// Focus refers to indexes in the same publication's field and choice lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionFocus {
    pub field: usize,
    pub choice: usize,
}

#[derive(Clone, Default)]
pub(crate) struct SelectionView {
    pub(crate) fields: Box<[ScreenSelection]>,
    pub(crate) focus: Option<SelectionFocus>,
    pub(crate) scrollbars: Box<[super::scrollbar::ScreenScrollbar]>,
}
