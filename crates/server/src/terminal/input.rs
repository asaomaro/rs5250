//! The local HTTP vocabulary maps onto native actions without exposing arbitrary wire codes.

use serde::Deserialize;
use ts5250_tn5250::{
    aid_keys::AidKey,
    datastream::input::{
        ChoiceAction, InputAction, InputKey, PointerButton, PointerPhase, ScrollbarTarget,
    },
    session::interaction::Interaction,
};

pub(super) const MAX_TEXT_CHARS: usize = 64;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Command {
    pub version: String,
    pub action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Action {
    Text {
        text: String,
    },
    Key {
        key: String,
    },
    Aid {
        key: String,
    },
    Acknowledge,
    Pointer {
        row: u8,
        column: u8,
        button: Button,
        phase: Phase,
        shifted: bool,
    },
    Choose {
        field: u16,
        choice: u16,
        operation: Choice,
    },
    ScrollChoice {
        field: u16,
        row: u8,
    },
    ScrollbarClick {
        bar: u16,
        offset: u8,
    },
    ScrollbarDrag {
        bar: u16,
        attached: bool,
        from: u8,
        to: u8,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Phase {
    Press,
    Click,
    DoubleClick,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Choice {
    Select,
    Deselect,
    Activate,
}

impl Action {
    /// Validate the entire HTTP input before admitting the first native action.
    pub(super) fn into_steps(self) -> Option<Vec<Interaction>> {
        let action = match self {
            Self::Text { text } => {
                let count = text.chars().count();
                if count == 0 || count > MAX_TEXT_CHARS || text.chars().any(char::is_control) {
                    return None;
                }
                return Some(
                    text.chars()
                        .map(|ch| Interaction::Input(InputAction::Character(ch)))
                        .collect(),
                );
            }
            Self::Key { key } => InputAction::Key(match key.as_str() {
                "left" => InputKey::Left,
                "right" => InputKey::Right,
                "up" => InputKey::Up,
                "down" => InputKey::Down,
                "tab" => InputKey::Tab,
                "back_tab" => InputKey::BackTab,
                "home" => InputKey::Home,
                "end" => InputKey::End,
                "newline" => InputKey::Newline,
                "insert" => InputKey::ToggleInsert,
                "backspace" => InputKey::Backspace,
                "delete" => InputKey::Delete,
                "erase_eof" => InputKey::EraseEof,
                "erase_input" => InputKey::EraseInput,
                "erase_field" => InputKey::EraseField,
                "field_exit" => InputKey::FieldExit,
                "field_plus" => InputKey::FieldPlus,
                "field_minus" => InputKey::FieldMinus,
                "dup" => InputKey::Dup,
                "field_mark" => InputKey::FieldMark,
                "reset" => InputKey::Reset,
                _ => return None,
            }),
            Self::Aid { key } => InputAction::Aid(AidKey::parse(&key)?),
            Self::Acknowledge => return Some(vec![Interaction::AcknowledgeMessage]),
            Self::Pointer {
                row,
                column,
                button,
                phase,
                shifted,
            } => InputAction::Pointer {
                row: usize::from(row),
                column: usize::from(column),
                button: match button {
                    Button::Left => PointerButton::Left,
                    Button::Middle => PointerButton::Middle,
                    Button::Right => PointerButton::Right,
                },
                phase: match phase {
                    Phase::Press => PointerPhase::Press,
                    Phase::Click => PointerPhase::Click,
                    Phase::DoubleClick => PointerPhase::DoubleClick,
                },
                shifted,
            },
            Self::Choose {
                field,
                choice,
                operation,
            } => InputAction::Choose {
                field: usize::from(field),
                choice: usize::from(choice),
                action: match operation {
                    Choice::Select => ChoiceAction::Select,
                    Choice::Deselect => ChoiceAction::Deselect,
                    Choice::Activate => ChoiceAction::Activate,
                },
            },
            Self::ScrollChoice { field, row } => InputAction::SelectionScroll {
                field: usize::from(field),
                row: usize::from(row),
            },
            Self::ScrollbarClick { bar, offset } => InputAction::ScrollbarClick {
                bar: usize::from(bar),
                offset: usize::from(offset),
            },
            Self::ScrollbarDrag {
                bar,
                attached,
                from,
                to,
            } => {
                let bar = usize::from(bar);
                let target = if attached {
                    ScrollbarTarget::Attached(bar)
                } else {
                    ScrollbarTarget::Standalone(bar)
                };
                InputAction::ScrollbarDrag {
                    target,
                    from: usize::from(from),
                    to: usize::from(to),
                }
            }
        };
        Some(vec![Interaction::Input(action)])
    }
}
