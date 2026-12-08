//! Public status is secret-free; private edit→completion/navigation retains accepted values on domain rejection (native-display-input D35).
//! Public dispatch owns input gates and logical AID effects; private edit/navigation helpers share its one transaction.
use super::frame::Frame;
use crate::aid_keys::AidKey;

/// Typed input keeps character payloads separate from keys and active zero-based coordinates.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InputAction {
    Character(char),
    Key(InputKey),
    Aid(AidKey),
    MoveTo {
        row: usize,
        column: usize,
    },
    /// Coordinates refer to the versioned presentation, with zero-based row and column.
    Pointer {
        row: usize,
        column: usize,
        button: PointerButton,
        phase: PointerPhase,
        shifted: bool,
    },
    Choose {
        field: usize,
        choice: usize,
        action: ChoiceAction,
    },
    /// The row is zero-based within the attached vertical bar.
    SelectionScroll {
        field: usize,
        row: usize,
    },
    /// The bar indexes the versioned standalone list. Offset is relative to its physical axis.
    ScrollbarClick {
        bar: usize,
        offset: usize,
    },
    /// From and to are physical offsets on the same versioned bar.
    ScrollbarDrag {
        target: ScrollbarTarget,
        from: usize,
        to: usize,
    },
}
impl std::fmt::Debug for InputAction {
    /// Characters are secret input even before acceptance.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Character(_) => f.write_str("Character(<redacted>)"),
            Self::Key(key) => std::fmt::Debug::fmt(key, f),
            Self::Aid(key) => std::fmt::Debug::fmt(key, f),
            Self::MoveTo { row, column } => f
                .debug_struct("MoveTo")
                .field("row", row)
                .field("column", column)
                .finish(),
            Self::Pointer {
                row,
                column,
                button,
                phase,
                shifted,
            } => f
                .debug_struct("Pointer")
                .field("row", row)
                .field("column", column)
                .field("button", button)
                .field("phase", phase)
                .field("shifted", shifted)
                .finish(),
            Self::Choose {
                field,
                choice,
                action,
            } => f
                .debug_struct("Choose")
                .field("field", field)
                .field("choice", choice)
                .field("action", action)
                .finish(),
            Self::SelectionScroll { field, row } => f
                .debug_struct("SelectionScroll")
                .field("field", field)
                .field("row", row)
                .finish(),
            Self::ScrollbarClick { bar, offset } => f
                .debug_struct("ScrollbarClick")
                .field("bar", bar)
                .field("offset", offset)
                .finish(),
            Self::ScrollbarDrag { target, from, to } => f
                .debug_struct("ScrollbarDrag")
                .field("target", target)
                .field("from", from)
                .field("to", to)
                .finish(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Right,
    Middle,
}

/// Click is the committed release of a click. Scrollbar dragging has its own operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerPhase {
    Press,
    Click,
    DoubleClick,
}

/// An index into either the standalone list or the selection list for this display version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollbarTarget {
    Standalone(usize),
    Attached(usize),
}

/// The indexes in Choose refer to the field and choice lists in the submitted display version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceAction {
    Select,
    Deselect,
    Activate,
}
/// Closed native key vocabulary contains no browser or legacy keycodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKey {
    Left,
    Right,
    Up,
    Down,
    Tab,
    BackTab,
    Home,
    End,
    Newline,
    ToggleInsert,
    Backspace,
    Delete,
    EraseEof,
    EraseInput,
    EraseField,
    FieldExit,
    FieldPlus,
    FieldMinus,
    Dup,
    FieldMark,
    Reset,
}
/// A blocked operation performs no editing; HostError additionally emits the protocol alarm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputBlock {
    Locked,
    AwaitingHelp,
    HostError,
}
/// Domain refusal preserves accepted earlier suboperations; resource errors roll back the entire transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputRejection {
    Operator(u8),
    Encoding,
    ReturnCapacity,
}
/// Outcome is independent of the committed masked snapshot and actual wire effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputOutcome {
    Accepted,
    Ignored(InputBlock),
    Rejected(InputRejection),
}
/// Successful publication owns the same output contract as received records.
#[derive(Debug)]
pub struct InputApplied {
    pub applied: super::apply::Applied,
    pub outcome: InputOutcome,
    /// The action committed an AID waiting for READ. A pointer awaiting unlock or double-click expiry has only accepted its gesture.
    pub queued_aid: Option<super::effects::PendingAidId>,
}

mod aid;
mod dispatch;
pub mod draft;
pub(super) mod gui;
pub(super) mod mouse;
pub(super) mod sysreq;

/// A committed keyboard/caret view carries no field values, host bytes or pending input text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputStatus {
    pub cursor: usize,
    pub cursor_visible: bool,
    pub locked: bool,
    pub insert: bool,
    pub awaiting_help: bool,
    pub sysreq: bool,
}
impl InputStatus {
    /// Status is derived from its protocol owner, never inferred from visible screen text.
    pub(super) fn from_frame(frame: &Frame, sysreq: bool) -> Self {
        Self {
            cursor: frame.controls.cursor,
            cursor_visible: frame
                .controls
                .highlight_focus
                .is_none_or(|focus| !focus.hide_cursor),
            locked: frame.controls.keyboard_locked,
            insert: frame.controls.insert_mode,
            awaiting_help: frame.controls.error_help,
            sysreq,
        }
    }
}

// Private preparation shares physical span truth with publication; it does not expose an accepted input stub.
mod character;
pub(super) mod edit;
mod tables;

mod navigation;
mod validation;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod sysreq_tests;
