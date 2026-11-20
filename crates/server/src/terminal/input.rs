//! The local HTTP vocabulary maps onto native actions without exposing arbitrary wire codes.

use serde::Deserialize;
use ts5250_tn3270::{
    datastream::{Aid, FunctionKey},
    edit::EditKey,
};
use ts5250_tn5250::{
    aid_keys::AidKey,
    datastream::input::{
        ChoiceAction, InputAction, InputKey, PointerButton, PointerPhase, ScrollbarTarget,
    },
    session::interaction::Interaction,
};
use ts5250_vt::{
    geometry::Size,
    input::{Key as VtKey, Modifiers as VtModifiers},
};

pub(super) const MAX_TEXT_CHARS: usize = 64;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Command<A = Action> {
    pub version: String,
    pub action: A,
}

pub(crate) enum SavedAction {
    Tn5250(Vec<Interaction>),
    Tn3270(Tn3270Input),
    Vt(VtInput),
}

impl SavedAction {
    pub(super) const fn uses_vt_input_version(&self) -> bool {
        matches!(
            self,
            Self::Vt(VtInput::Key(..) | VtInput::Text(_) | VtInput::Paste(_))
        )
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Tn3270Action {
    Text { text: String },
    Key { key: String },
    Aid { key: String },
    Cursor { row: u16, column: u16 },
}

pub(crate) enum Tn3270Input {
    Text(String),
    Edit(EditKey),
    Insert,
    Aid(Aid),
    Cursor { row: u16, column: u16 },
}

impl Tn3270Action {
    pub(crate) fn validated(self) -> Option<SavedAction> {
        let action = match self {
            Self::Text { text } if valid_text(&text) => Tn3270Input::Text(text),
            Self::Text { .. } => return None,
            Self::Key { key } if key == "insert" => Tn3270Input::Insert,
            Self::Key { key } => Tn3270Input::Edit(match key.as_str() {
                "home" => EditKey::Home,
                "tab" => EditKey::Tab,
                "back_tab" => EditKey::BackTab,
                "left" => EditKey::Left,
                "right" => EditKey::Right,
                "up" => EditKey::Up,
                "down" => EditKey::Down,
                "newline" => EditKey::NewLine,
                "backspace" => EditKey::Backspace,
                "erase" => EditKey::Erase,
                "delete" => EditKey::Delete,
                "erase_eof" => EditKey::EraseEof,
                "erase_input" => EditKey::EraseInput,
                "dup" => EditKey::Dup,
                "field_mark" => EditKey::FieldMark,
                _ => return None,
            }),
            Self::Aid { key } => Tn3270Input::Aid(match key.as_str() {
                "Enter" => Aid::Enter,
                "Clear" => Aid::Clear,
                "PA1" => Aid::Pa1,
                "PA2" => Aid::Pa2,
                "PA3" => Aid::Pa3,
                key => Aid::Pf(FunctionKey::new(function_number(key)?)?),
            }),
            Self::Cursor { row, column } => Tn3270Input::Cursor { row, column },
        };
        Some(SavedAction::Tn3270(action))
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Modifiers {
    shift: bool,
    alt: bool,
    control: bool,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum VtAction {
    Text {
        text: String,
    },
    Paste {
        text: String,
    },
    Key {
        key: String,
        #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
        modifiers: Modifiers,
    },
    Resize {
        rows: u16,
        columns: u16,
    },
}

pub(crate) enum VtInput {
    Text(String),
    Paste(String),
    Key(VtKey, VtModifiers),
    Resize(Size),
}

impl VtAction {
    pub(crate) fn validated(self) -> Option<SavedAction> {
        let action = match self {
            Self::Text { text } if !text.is_empty() && !text.chars().any(char::is_control) => {
                VtInput::Text(text)
            }
            Self::Paste { text } if !text.is_empty() => VtInput::Paste(text),
            Self::Text { .. } | Self::Paste { .. } => return None,
            Self::Key { key, modifiers } => {
                let key = match key.as_str() {
                    "enter" => VtKey::Enter,
                    "tab" => VtKey::Tab,
                    "backspace" => VtKey::Backspace,
                    "escape" => VtKey::Escape,
                    "insert" => VtKey::Insert,
                    "delete" => VtKey::Delete,
                    "left" => VtKey::Left,
                    "right" => VtKey::Right,
                    "up" => VtKey::Up,
                    "down" => VtKey::Down,
                    "home" => VtKey::Home,
                    "end" => VtKey::End,
                    "page_up" => VtKey::PageUp,
                    "page_down" => VtKey::PageDown,
                    text if modifiers.control && text.len() == 1 => {
                        VtKey::Control(text.chars().next()?)
                    }
                    key => VtKey::Function(function_number(key).filter(|n| (1..=20).contains(n))?),
                };
                VtInput::Key(
                    key,
                    VtModifiers {
                        shift: modifiers.shift,
                        alt: modifiers.alt,
                        control: modifiers.control,
                    },
                )
            }
            Self::Resize { rows, columns } => VtInput::Resize(Size::new(rows, columns).ok()?),
        };
        Some(SavedAction::Vt(action))
    }
}

fn function_number(key: &str) -> Option<u8> {
    let number = key.strip_prefix('F')?;
    if number.starts_with('0') || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    number.parse().ok()
}

fn valid_text(text: &str) -> bool {
    (1..=MAX_TEXT_CHARS).contains(&text.chars().count()) && !text.chars().any(char::is_control)
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Action {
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
pub(crate) enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    Press,
    Click,
    DoubleClick,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Choice {
    Select,
    Deselect,
    Activate,
}

impl Action {
    /// Validate the entire HTTP input before admitting the first native action.
    pub(crate) fn into_steps(self) -> Option<Vec<Interaction>> {
        let action = match self {
            Self::Text { text } => {
                if !valid_text(&text) {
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
