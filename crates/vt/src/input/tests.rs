use crate::screen::{MouseEncoding, MouseMode};

use super::*;

const NONE: Modifiers = Modifiers {
    shift: false,
    alt: false,
    control: false,
};
const ALL: Modifiers = Modifiers {
    shift: true,
    alt: true,
    control: true,
};

#[test]
fn named_keys_encode_complete_function_ranges_and_application_modes() {
    let normal = Modes::default();
    let application = Modes {
        application_cursor: true,
        application_keypad: true,
        ..normal
    };
    for (key_name, final_byte) in [
        (Key::Up, b'A'),
        (Key::Down, b'B'),
        (Key::Right, b'C'),
        (Key::Left, b'D'),
        (Key::Home, b'H'),
        (Key::End, b'F'),
    ] {
        assert_eq!(
            key(key_name, NONE, normal, Backspace::Delete)
                .unwrap()
                .expose(),
            [27, b'[', final_byte]
        );
        assert_eq!(
            key(key_name, NONE, application, Backspace::Delete)
                .unwrap()
                .expose(),
            [27, b'O', final_byte]
        );
        assert_eq!(
            key(key_name, ALL, application, Backspace::Delete)
                .unwrap()
                .expose(),
            [27, b'[', b'1', b';', b'8', final_byte]
        );
    }
    let expected = [
        b"\x1bOP".as_slice(),
        b"\x1bOQ",
        b"\x1bOR",
        b"\x1bOS",
        b"\x1b[15~",
        b"\x1b[17~",
        b"\x1b[18~",
        b"\x1b[19~",
        b"\x1b[20~",
        b"\x1b[21~",
        b"\x1b[23~",
        b"\x1b[24~",
        b"\x1b[25~",
        b"\x1b[26~",
        b"\x1b[28~",
        b"\x1b[29~",
        b"\x1b[31~",
        b"\x1b[32~",
        b"\x1b[33~",
        b"\x1b[34~",
    ];
    for (number, expected) in (1..=20).zip(expected) {
        assert_eq!(
            key(Key::Function(number), NONE, normal, Backspace::Delete)
                .unwrap()
                .expose(),
            expected
        );
    }
    for (named, expected) in [
        (Key::Insert, b"\x1b[2;8~"),
        (Key::Delete, b"\x1b[3;8~"),
        (Key::PageUp, b"\x1b[5;8~"),
        (Key::PageDown, b"\x1b[6;8~"),
    ] {
        assert_eq!(
            key(named, ALL, normal, Backspace::Delete).unwrap().expose(),
            expected
        );
    }
    for invalid in [
        Key::Function(0),
        Key::Function(21),
        Key::Keypad(Keypad::Digit(10)),
        Key::Control('日'),
    ] {
        assert_eq!(
            key(invalid, NONE, normal, Backspace::Delete).unwrap_err(),
            InputError::InvalidKey
        );
    }
}

#[test]
fn keypad_enter_tab_backspace_and_control_have_fixed_byte_overrides() {
    let std = Modes::default();
    let new_line = Modes {
        new_line: true,
        ..std
    };
    let application = Modes {
        application_keypad: true,
        ..new_line
    };
    let send = |name, modifier, modes, backspace| key(name, modifier, modes, backspace).unwrap();
    assert_eq!(
        send(Key::Enter, NONE, std, Backspace::Delete).expose(),
        b"\r"
    );
    assert_eq!(
        send(Key::Enter, ALL, new_line, Backspace::Delete).expose(),
        b"\x1b\r\n"
    );
    assert_eq!(
        send(
            Key::Keypad(Keypad::Enter),
            NONE,
            new_line,
            Backspace::Delete
        )
        .expose(),
        b"\r\n"
    );
    assert_eq!(
        send(
            Key::Keypad(Keypad::Enter),
            NONE,
            application,
            Backspace::Delete
        )
        .expose(),
        b"\x1bOM"
    );
    assert_eq!(
        send(Key::Tab, ALL, std, Backspace::Delete).expose(),
        b"\x1b[Z"
    );
    assert_eq!(
        send(Key::Escape, ALL, std, Backspace::Delete).expose(),
        b"\x1b\x1b"
    );
    assert_eq!(
        send(Key::Backspace, NONE, std, Backspace::Delete).expose(),
        b"\x7f"
    );
    assert_eq!(
        send(Key::Backspace, NONE, std, Backspace::Backspace).expose(),
        b"\x08"
    );
    for (value, expected) in [
        (' ', 0),
        ('@', 0),
        ('a', 1),
        ('z', 26),
        ('[', 27),
        ('\\', 28),
        (']', 29),
        ('^', 30),
        ('_', 31),
        ('?', 127),
    ] {
        assert_eq!(
            send(Key::Control(value), ALL, std, Backspace::Delete).expose(),
            [27, expected]
        );
    }
    for digit in 0..=9 {
        let name = Key::Keypad(Keypad::Digit(digit));
        assert_eq!(
            send(name, NONE, std, Backspace::Delete).expose(),
            [b'0' + digit]
        );
        assert_eq!(
            send(name, NONE, application, Backspace::Delete).expose(),
            [27, b'O', b'p' + digit]
        );
    }
    for (name, normal, application_byte) in [
        (Keypad::Add, b'+', b'k'),
        (Keypad::Subtract, b'-', b'm'),
        (Keypad::Multiply, b'*', b'j'),
        (Keypad::Divide, b'/', b'o'),
        (Keypad::Decimal, b'.', b'n'),
    ] {
        assert_eq!(
            send(Key::Keypad(name), NONE, std, Backspace::Delete).expose(),
            [normal]
        );
        assert_eq!(
            send(Key::Keypad(name), NONE, application, Backspace::Delete).expose(),
            [27, b'O', application_byte]
        );
    }
}

#[test]
fn text_and_paste_validate_whole_body_then_normalize_and_encode() {
    let modes = Modes {
        bracketed_paste: true,
        ..Modes::default()
    };
    let converted = text("日🦀", Encoding::ShiftJis, true).unwrap();
    assert_eq!(converted.expose(), b"\x1b\x93\xfa?");
    assert_eq!(converted.replacements, 1);
    assert_eq!(
        format!("{converted:?}"),
        "Prepared { bytes: 4, replacements: 1 }"
    );
    assert_eq!(
        paste("A\r\nB\nC\rD\tE", Encoding::Utf8, modes)
            .unwrap()
            .expose(),
        b"\x1b[200~A\rB\rC\rD\tE\x1b[201~"
    );
    assert_eq!(paste("", Encoding::Utf8, modes).unwrap().expose(), b"");
    for rejected in ["safe\x1b[201~tail", "A\0B", "A\u{85}B", "A\x7fB"] {
        assert_eq!(
            paste(rejected, Encoding::Utf8, modes).unwrap_err(),
            InputError::ControlInText
        );
    }
    for rejected in ["A\tB", "A\rB", "A\nB", "A\x1bB"] {
        assert_eq!(
            text(rejected, Encoding::Utf8, false).unwrap_err(),
            InputError::ControlInText
        );
    }
    assert_eq!(
        paste(&"a".repeat(MAX_TEXT_BYTES), Encoding::Utf8, modes)
            .unwrap()
            .expose()
            .len(),
        MAX_TEXT_BYTES + 12
    );
    assert_eq!(
        paste(&"a".repeat(MAX_TEXT_BYTES + 1), Encoding::Utf8, modes).unwrap_err(),
        InputError::Limit
    );
}

#[test]
fn mouse_reports_are_bounded_and_respect_tracking_mode() {
    let size = Size::new(128, 512).unwrap();
    let event = |action, row, column, modifiers| MouseEvent {
        action,
        row,
        column,
        modifiers,
    };
    let press = MouseAction::Press(MouseButton::Middle);
    let release = MouseAction::Release(MouseButton::Right);
    let move_empty = MouseAction::Motion(None);
    let move_drag = MouseAction::Motion(Some(MouseButton::Left));
    let modes = Modes {
        mouse: MouseMode::Click,
        ..Modes::default()
    };
    assert_eq!(
        mouse(event(press, 0, 222, NONE), modes, size)
            .unwrap()
            .expose(),
        [27, b'[', b'M', 33, 255, 33]
    );
    assert!(
        mouse(event(press, 0, 223, NONE), modes, size)
            .unwrap()
            .expose()
            .is_empty()
    );
    assert!(
        mouse(event(move_drag, 0, 0, NONE), modes, size)
            .unwrap()
            .expose()
            .is_empty()
    );
    assert_eq!(
        mouse(event(release, 1, 0, ALL), modes, size)
            .unwrap()
            .expose(),
        [27, b'[', b'M', 63, 33, 34]
    );
    assert_eq!(
        mouse(event(press, 128, 0, NONE), modes, size).unwrap_err(),
        InputError::OutsideScreen
    );

    let drag = Modes {
        mouse: MouseMode::Drag,
        mouse_encoding: MouseEncoding::Sgr,
        ..modes
    };
    assert_eq!(
        mouse(event(move_drag, 127, 511, ALL), drag, size)
            .unwrap()
            .expose(),
        b"\x1b[<60;512;128M"
    );
    assert_eq!(
        mouse(event(release, 0, 0, NONE), drag, size)
            .unwrap()
            .expose(),
        b"\x1b[<2;1;1m"
    );
    assert!(
        mouse(event(move_empty, 0, 0, NONE), drag, size)
            .unwrap()
            .expose()
            .is_empty()
    );
    let any = Modes {
        mouse: MouseMode::Any,
        ..drag
    };
    assert_eq!(
        mouse(event(move_empty, 0, 0, NONE), any, size)
            .unwrap()
            .expose(),
        b"\x1b[<35;1;1M"
    );
    assert_eq!(
        mouse(
            event(MouseAction::Wheel(WheelDirection::Down), 1, 2, NONE),
            any,
            size
        )
        .unwrap()
        .expose(),
        b"\x1b[<65;3;2M"
    );
}
