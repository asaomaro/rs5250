//! The local HTTP vocabulary maps onto native actions without exposing arbitrary wire codes.

use serde::Deserialize;
use ts5250_tn3270::{
    datastream::{Aid, FunctionKey},
    edit::EditKey,
    session::IbmIKey,
};
use ts5250_tn5250::{
    aid_keys::AidKey,
    datastream::input::{
        ChoiceAction, InputAction, InputKey, PointerButton, PointerPhase, ScrollbarTarget,
        draft::{Completion, CompletionKey, Draft, DraftEdit, DraftValue, FieldDraft},
    },
    session::interaction::Interaction,
};
use ts5250_vt::{
    geometry::Size,
    input::{
        Key as VtKey, Keypad as VtKeypad, Modifiers as VtModifiers, MouseAction, MouseButton,
        MouseEvent, WheelDirection,
    },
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
            Self::Vt(
                VtInput::Key(..) | VtInput::Text { .. } | VtInput::Paste(_) | VtInput::Mouse(_)
            )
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
    Reset,
    Aid(Aid),
    Function(FunctionKey),
    IbmIKey(IbmIKey),
    PageUp,
    PageDown,
    Cursor { row: u16, column: u16 },
}

impl Tn3270Action {
    pub(crate) fn validated(self) -> Option<SavedAction> {
        let action = match self {
            Self::Text { text } if valid_text(&text) => Tn3270Input::Text(text),
            Self::Text { .. } => return None,
            Self::Key { key } if key == "insert" => Tn3270Input::Insert,
            Self::Key { key } if key == "reset" => Tn3270Input::Reset,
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
            Self::Aid { key } => match key.as_str() {
                "Enter" => Tn3270Input::Aid(Aid::Enter),
                "Clear" => Tn3270Input::Aid(Aid::Clear),
                "PA1" => Tn3270Input::Aid(Aid::Pa1),
                "PA2" => Tn3270Input::Aid(Aid::Pa2),
                "PA3" => Tn3270Input::Aid(Aid::Pa3),
                "Attn" => Tn3270Input::IbmIKey(IbmIKey::Attention),
                "SysReq" => Tn3270Input::IbmIKey(IbmIKey::SystemRequest),
                "Help" => Tn3270Input::IbmIKey(IbmIKey::Help),
                "Print" => Tn3270Input::IbmIKey(IbmIKey::Print),
                "PageUp" => Tn3270Input::PageUp,
                "PageDown" => Tn3270Input::PageDown,
                key => Tn3270Input::Function(FunctionKey::new(function_number(key)?)?),
            },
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
        #[serde(default)]
        alt: bool,
    },
    Paste {
        text: String,
    },
    Key {
        key: String,
        #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
        modifiers: Modifiers,
    },
    Mouse {
        button: u8,
        row: u16,
        column: u16,
        pressed: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        alt: bool,
        #[serde(default)]
        ctrl: bool,
    },
    Resize {
        rows: u16,
        columns: u16,
    },
}

pub(crate) enum VtInput {
    Text { text: String, alt: bool },
    Paste(String),
    Key(VtKey, VtModifiers),
    Mouse(MouseEvent),
    Resize(Size),
}

impl VtAction {
    pub(crate) fn validated(self) -> Option<SavedAction> {
        let action = match self {
            Self::Text { text, alt }
                if !text.is_empty() && !text.chars().any(char::is_control) =>
            {
                VtInput::Text { text, alt }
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
                    "Keypad0" | "keypad_0" => VtKey::Keypad(VtKeypad::Digit(0)),
                    "Keypad1" | "keypad_1" => VtKey::Keypad(VtKeypad::Digit(1)),
                    "Keypad2" | "keypad_2" => VtKey::Keypad(VtKeypad::Digit(2)),
                    "Keypad3" | "keypad_3" => VtKey::Keypad(VtKeypad::Digit(3)),
                    "Keypad4" | "keypad_4" => VtKey::Keypad(VtKeypad::Digit(4)),
                    "Keypad5" | "keypad_5" => VtKey::Keypad(VtKeypad::Digit(5)),
                    "Keypad6" | "keypad_6" => VtKey::Keypad(VtKeypad::Digit(6)),
                    "Keypad7" | "keypad_7" => VtKey::Keypad(VtKeypad::Digit(7)),
                    "Keypad8" | "keypad_8" => VtKey::Keypad(VtKeypad::Digit(8)),
                    "Keypad9" | "keypad_9" => VtKey::Keypad(VtKeypad::Digit(9)),
                    "KeypadEnter" | "keypad_enter" => VtKey::Keypad(VtKeypad::Enter),
                    "KeypadPlus" | "keypad_plus" => VtKey::Keypad(VtKeypad::Add),
                    "KeypadMinus" | "keypad_minus" => VtKey::Keypad(VtKeypad::Subtract),
                    "KeypadMultiply" | "keypad_multiply" => VtKey::Keypad(VtKeypad::Multiply),
                    "KeypadDivide" | "keypad_divide" => VtKey::Keypad(VtKeypad::Divide),
                    "KeypadDecimal" | "keypad_decimal" => VtKey::Keypad(VtKeypad::Decimal),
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
            Self::Mouse {
                button,
                row,
                column,
                pressed,
                shift,
                alt,
                ctrl,
            } => {
                let action = match button {
                    0 => {
                        if pressed {
                            MouseAction::Press(MouseButton::Left)
                        } else {
                            MouseAction::Release(MouseButton::Left)
                        }
                    }
                    1 => {
                        if pressed {
                            MouseAction::Press(MouseButton::Middle)
                        } else {
                            MouseAction::Release(MouseButton::Middle)
                        }
                    }
                    2 => {
                        if pressed {
                            MouseAction::Press(MouseButton::Right)
                        } else {
                            MouseAction::Release(MouseButton::Right)
                        }
                    }
                    64 => MouseAction::Wheel(WheelDirection::Up),
                    65 => MouseAction::Wheel(WheelDirection::Down),
                    _ => return None,
                };
                VtInput::Mouse(MouseEvent {
                    action,
                    row,
                    column,
                    modifiers: VtModifiers {
                        shift,
                        alt,
                        control: ctrl,
                    },
                })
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
    CommitDraft {
        fields: Vec<DraftField>,
        cursor: u16,
        aid: String,
    },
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
#[serde(deny_unknown_fields)]
pub(crate) struct DraftField {
    pub(crate) start: u16,
    length: u16,
    edits: Vec<DraftCell>,
    completion: Option<DraftCompletion>,
    #[serde(default)]
    either_active: Option<bool>,
}

/// Build a single `DraftField` from a server-resolved secret string, rejecting control characters or overflow.
pub(crate) fn secret_draft_field(start: u16, length: u16, text: &str) -> Option<DraftField> {
    let len = usize::from(length);
    if len == 0 {
        return None;
    }
    let mut edits = Vec::with_capacity(len);
    let mut offset = 0usize;
    for ch in text.chars() {
        if ch.is_control() || offset >= len {
            return None;
        }
        edits.push(DraftCell {
            offset: u16::try_from(offset).ok()?,
            value: DraftCellValue::Character { character: ch },
        });
        offset += 1;
    }
    while offset < len {
        edits.push(DraftCell {
            offset: u16::try_from(offset).ok()?,
            value: DraftCellValue::Null,
        });
        offset += 1;
    }
    Some(DraftField {
        start,
        length,
        edits,
        completion: None,
        either_active: None,
    })
}

/// Convert validated `DraftField`s, cursor, and AID into TN5250 `SavedAction`.
pub(crate) fn commit_draft_steps(
    mut fields: Vec<DraftField>,
    cursor: u16,
    aid: String,
) -> Option<SavedAction> {
    fields.sort_by_key(|field| field.start);
    Action::CommitDraft {
        fields,
        cursor,
        aid,
    }
    .into_steps()
    .map(SavedAction::Tn5250)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftCell {
    offset: u16,
    value: DraftCellValue,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum DraftCellValue {
    Character { character: char },
    Null,
    Retain { source: u16, length: u16 },
    Dup,
    FieldMark,
    ShiftOut,
    ShiftIn,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftCompletion {
    offset: u16,
    key: DraftCompletionKey,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum DraftCompletionKey {
    Exit,
    Plus,
    Minus,
}

/// Contextual field, glyph and character checks remain with the native candidate owner.
fn draft(fields: Vec<DraftField>, cursor: u16, aid: String) -> Option<Draft> {
    let aid = AidKey::parse(&aid)?;
    if fields.len() > 128 || usize::from(cursor) >= 27 * 132 {
        return None;
    }
    let mut count = 0usize;
    let mut end = 0usize;
    let mut native = Vec::with_capacity(fields.len());
    for field in fields {
        let start = usize::from(field.start);
        let length = usize::from(field.length);
        count = count.checked_add(field.edits.len())?;
        if count > 4096 || length == 0 || start < end {
            return None;
        }
        end = start.checked_add(length)?;
        if end > 27 * 132
            || field
                .completion
                .as_ref()
                .is_some_and(|c| usize::from(c.offset) > length)
        {
            return None;
        }
        let mut edits = Vec::with_capacity(field.edits.len());
        let mut written = 0;
        for cell in field.edits {
            let offset = usize::from(cell.offset);
            let (value, width) = match cell.value {
                DraftCellValue::Character { character } if !character.is_control() => {
                    (DraftValue::Character(character), 1)
                }
                DraftCellValue::Character { .. } => return None,
                DraftCellValue::Null => (DraftValue::Null, 1),
                DraftCellValue::Retain {
                    source,
                    length: retained,
                } => {
                    let source = usize::from(source);
                    let retained = usize::from(retained);
                    if retained == 0 || source.checked_add(retained)? > length {
                        return None;
                    }
                    (
                        DraftValue::Retain {
                            source,
                            length: retained,
                        },
                        retained,
                    )
                }
                DraftCellValue::Dup => (DraftValue::Dup, 1),
                DraftCellValue::FieldMark => (DraftValue::FieldMark, 1),
                DraftCellValue::ShiftOut => (DraftValue::ShiftOut, 1),
                DraftCellValue::ShiftIn => (DraftValue::ShiftIn, 1),
            };
            if offset < written {
                return None;
            }
            written = offset.checked_add(width)?;
            if written > length {
                return None;
            }
            edits.push(DraftEdit { offset, value });
        }
        let completion = field.completion.map(|completion| Completion {
            offset: usize::from(completion.offset),
            key: match completion.key {
                DraftCompletionKey::Exit => CompletionKey::Exit,
                DraftCompletionKey::Plus => CompletionKey::Plus,
                DraftCompletionKey::Minus => CompletionKey::Minus,
            },
        });
        native.push(FieldDraft {
            start,
            length,
            edits,
            completion,
            either_active: field.either_active,
        });
    }
    Some(Draft {
        fields: native,
        cursor: usize::from(cursor),
        aid,
    })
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
            Self::CommitDraft {
                fields,
                cursor,
                aid,
            } => {
                return Some(vec![Interaction::CommitDraft(std::sync::Arc::new(draft(
                    fields, cursor, aid,
                )?))]);
            }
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

#[cfg(test)]
mod draft_tests {
    use super::*;
    use serde_json::{Value, json};

    fn command(value: Value) -> Option<Vec<Interaction>> {
        serde_json::from_value::<Action>(value).ok()?.into_steps()
    }
    fn value(edits: Value) -> Value {
        json!({"type":"commit_draft", "cursor":2, "aid":"Enter", "fields":[{"start":2,"length":4,"edits":edits}]})
    }

    #[test]
    fn semantic_draft_is_one_owned_session_intent() {
        let steps = command(value(json!([
            {"offset":0,"value":{"kind":"character","character":"A"}},
            {"offset":1,"value":{"kind":"retain","source":2,"length":2}},
            {"offset":3,"value":{"kind":"null"}}
        ])))
        .unwrap();
        assert_eq!(steps.len(), 1);
        let Interaction::CommitDraft(draft) = &steps[0] else {
            panic!("expected draft")
        };
        assert_eq!(draft.fields.len(), 1);
        assert_eq!(draft.fields[0].edits.len(), 3);
        assert!(!format!("{steps:?}").contains("Character"));
    }

    #[test]
    fn draft_rejects_ambiguous_shape_and_foreign_retention() {
        for edits in [
            json!([{"offset":0,"value":{"kind":"character","character":"AB"}}]),
            json!([{"offset":0,"value":{"kind":"character","character":"\n"}}]),
            json!([{"offset":0,"value":{"kind":"retain","source":3,"length":2}}]),
            json!([{"offset":0,"value":{"kind":"retain","source":0,"length":0}}]),
            json!([{"offset":0,"value":{"kind":"retain","source":0,"length":2}},{"offset":1,"value":{"kind":"null"}}]),
            json!([{"offset":0,"value":{"kind":"raw","bytes":[193]}}]),
            json!([{"offset":0,"value":{"kind":"character","character":"A","wire":"A"}}]),
            json!([{"offset":-1,"value":{"kind":"null"}}]),
            json!([{"offset":65536,"value":{"kind":"null"}}]),
            json!({}),
        ] {
            assert!(command(value(edits)).is_none());
        }
        let mut duplicate = value(json!([]));
        duplicate["fields"] =
            json!([{"start":2,"length":4,"edits":[]},{"start":2,"length":4,"edits":[]}]);
        assert!(command(duplicate).is_none());
        let mut virtual_end = value(json!([]));
        virtual_end["fields"][0]["completion"] = json!({"offset":4,"key":"exit"});
        assert!(command(virtual_end).is_some());
        let mut invalid = value(json!([]));
        invalid["fields"][0]["completion"] = json!({"offset":5,"key":"exit"});
        assert!(command(invalid).is_none());
    }
}
