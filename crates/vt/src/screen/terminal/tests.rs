use crate::{
    codec::Encoding,
    parser::Parser,
    screen::{Color, Width},
};

use super::*;

fn terminal(rows: u16, columns: u16) -> Terminal {
    Terminal::new(Size::new(rows, columns).unwrap(), 10).unwrap()
}

fn apply(
    terminal: &mut Terminal,
    bytes: &[u8],
    budget: &mut Budget,
) -> Vec<Result<Effect, ApplyError>> {
    let mut parser = Parser::new(Encoding::Utf8).unwrap();
    let mut effects = Vec::new();
    let mut handle = |event| effects.push(terminal.apply(event, budget));
    for &byte in bytes {
        parser.push(byte, &mut handle).unwrap();
    }
    parser.flush_text(&mut handle).unwrap();
    effects
}

fn run(terminal: &mut Terminal, bytes: impl AsRef<[u8]>) -> Vec<Effect> {
    apply(terminal, bytes.as_ref(), &mut Budget::default())
        .into_iter()
        .map(Result::unwrap)
        .collect()
}

fn row(terminal: &Terminal, index: u16) -> String {
    terminal
        .buffer()
        .row(index)
        .unwrap()
        .filter_map(|cell| cell.scalar)
        .collect()
}

fn assert_cursor(terminal: &Terminal, row: u16, column: u16) {
    assert_eq!(terminal.buffer().cursor(), Cursor { row, column });
}

#[test]
fn c0_controls_shift_and_report_bell_without_printing() {
    let mut screen = terminal(3, 16);
    let effects = run(&mut screen, b"A\tB\x08C\x07\rD\x1b[20h\nE");
    assert!(effects.contains(&Effect::Bell));
    assert_eq!(row(&screen, 0), "D       C       ");
    assert_eq!(row(&screen, 1), "E               ");
    assert_cursor(&screen, 1, 1);
}

#[test]
fn custom_tabs_clear_and_counts_are_bounded() {
    let mut screen = terminal(3, 30);
    run(&mut screen, b"\x1b[1;5H\x1bH\r\t");
    assert_cursor(&screen, 0, 4);
    run(&mut screen, b"\x1b[0g\r\x1b[2I");
    assert_cursor(&screen, 0, 16);
    run(&mut screen, b"\x1b[999Z");
    assert_cursor(&screen, 0, 0);
    run(&mut screen, b"\x1b[3g\x1b[999I");
    assert_cursor(&screen, 0, 29);
}

#[test]
fn origin_motion_and_reports_share_physical_columns() {
    let mut screen = terminal(6, 9);
    let effects = run(
        &mut screen,
        "\x1b[2;5r\x1b[?6h\x1b[9;2H日\x1b[7A\x1b[6n\x1b[?6n\x1b[5n\x1b[c\x1b[>c",
    );
    let replies: Vec<_> = effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Reply(bytes) => Some(bytes),
            _ => None,
        })
        .collect();
    assert_eq!(
        replies,
        [b"\x1b[1;4R".as_slice(), b"\x1b[?1;4R", b"\x1b[0n", DA1, DA2,]
    );
    assert_eq!(screen.buffer().cell(4, 1).unwrap().width, Width::Wide);
    run(&mut screen, b"\x1b[?6l");
    assert_cursor(&screen, 0, 0);
}

#[test]
fn g0_g1_shift_and_alignment_respect_escape_intermediates() {
    let mut screen = terminal(2, 12);
    run(&mut screen, b"\x1b(0lqk\x1b)A\x0e#\x0fx\x1b%c");
    assert_eq!(row(&screen, 0), "┌─┐£│       ");
    run(&mut screen, b"\x1b#8");
    assert_eq!(row(&screen, 0), "EEEEEEEEEEEE");
    assert_eq!(row(&screen, 1), "EEEEEEEEEEEE");
}

#[test]
fn sgr_colors_and_resets_are_independent() {
    let mut screen = terminal(2, 6);
    run(&mut screen, b"\x1b[1;2;3;4;5;7;8;9;91;104mA\x1b[22;23;24;25;27;28;29;38:2::9:10:11;48;5;255mB\x1b[39;49mC");
    let hidden = screen.buffer().cell(0, 0).unwrap();
    assert!(hidden.style.hidden && hidden.style.italic && hidden.style.strike);
    assert_eq!(hidden.scalar, None);
    assert_eq!(hidden.style.foreground, Color::Indexed(9));
    assert_eq!(hidden.style.background, Color::Indexed(12));
    let styled = screen.buffer().cell(0, 1).unwrap();
    assert_eq!(styled.scalar, Some('B'));
    assert_eq!(
        styled.style,
        Style {
            foreground: Color::Rgb {
                red: 9,
                green: 10,
                blue: 11
            },
            background: Color::Indexed(255),
            ..Style::default()
        }
    );
    assert_eq!(screen.buffer().cell(0, 2).unwrap().style, Style::default());
}

#[test]
fn malformed_color_owns_all_its_components() {
    let mut screen = terminal(2, 6);
    run(&mut screen, b"\x1b[38;2;;4;9;1mA\x1b[0;48;2;300;2;3mB");
    assert_eq!(
        screen.buffer().cell(0, 0).unwrap().style,
        Style {
            bold: true,
            ..Style::default()
        }
    );
    assert_eq!(
        screen.buffer().cell(0, 1).unwrap().style.background,
        Color::Rgb {
            red: 255,
            green: 2,
            blue: 3
        }
    );
}

#[test]
fn edits_and_partial_regions_preserve_outside_rows_and_erase_background() {
    let mut screen = terminal(4, 5);
    run(
        &mut screen,
        b"top\r\nalpha\r\nbravo\r\nbot\x1b[2;3r\x1b[2;2H\x1b[41;1m\x1b[2@X\x1b[P\x1b[2X",
    );
    assert_eq!(row(&screen, 1), "aX   ");
    let blank = screen.buffer().cell(1, 2).unwrap();
    assert_eq!(
        blank.style,
        Style {
            background: Color::Indexed(1),
            ..Style::default()
        }
    );
    run(&mut screen, b"\x1b[2;1H\x1b[M");
    assert_eq!(row(&screen, 1), "bravo");
    assert_eq!(row(&screen, 2), "     ");
    run(&mut screen, b"\x1b[L\x1b[S\x1b[T");
    assert_eq!(row(&screen, 0), "top  ");
    assert_eq!(row(&screen, 1), "     ");
    assert_eq!(row(&screen, 2), "bravo");
    assert_eq!(row(&screen, 3), "bot  ");
    assert_eq!(screen.buffer().history_len(), 0);
}

#[test]
fn alternate_save_survives_repeated_enable_and_local_save() {
    let mut screen = terminal(3, 8);
    run(
        &mut screen,
        b"base\x1b[31m\x1b[?1049h\x1b[32m\ralt\x1b7\x1b[?1049h",
    );
    assert_eq!(row(&screen, 0), "alt     ");
    run(&mut screen, b"\x1b[!p\x1b[?1049lX");
    assert_eq!(row(&screen, 0), "baseX   ");
    assert_eq!(
        screen.buffer().cell(0, 4).unwrap().style.foreground,
        Color::Indexed(1)
    );
    run(&mut screen, b"\x1b[?1047h\r\x1b[?1048h\x1b[3;6H\x1b[?1048l");
    assert_cursor(&screen, 0, 0);
    run(&mut screen, b"\x1b[?1047l");
    assert_cursor(&screen, 0, 5);
}

#[test]
fn bracketed_paste_mouse_and_keypad_modes_follow_the_host() {
    let mut screen = terminal(2, 6);
    run(
        &mut screen,
        b"\x1b=\x1b[?1;3;5;1000;1002;1006;2004h\x1b[?1000;7;25l",
    );
    assert_eq!(
        screen.modes(),
        Modes {
            application_cursor: true,
            application_keypad: true,
            auto_wrap: false,
            cursor_visible: false,
            reverse_video: true,
            bracketed_paste: true,
            mouse: MouseMode::Drag,
            mouse_encoding: MouseEncoding::Sgr,
            columns_132: true,
            ..Modes::default()
        }
    );
    assert_eq!(screen.buffer().size().columns(), 6);
    run(&mut screen, b"\x1b>\x1b[?1003h\x1b[?1003;1006;2004l");
    assert_eq!(screen.modes().mouse, MouseMode::Off);
    assert_eq!(screen.modes().mouse_encoding, MouseEncoding::X10);
    assert!(!screen.modes().application_keypad);
    assert!(!screen.modes().bracketed_paste);
}

#[test]
fn title_clipboard_soft_reset_and_full_reset_have_distinct_effects() {
    let mut screen = terminal(2, 6);
    assert!(run(&mut screen, b"abc\x1b]2;window\x07").contains(&Effect::TitleChanged));
    assert_eq!(screen.title(), "window");
    assert_eq!(
        run(&mut screen, b"\x1b]52;c;YQ==\x07\x1bPqabc\x1b\\"),
        [Effect::None, Effect::None]
    );
    run(&mut screen, b"\x1b[?1h\x1b[!p");
    assert_eq!(screen.modes(), Modes::default());
    assert_eq!(screen.title(), "window");
    assert_eq!(row(&screen, 0), "abc   ");
    run(&mut screen, b"\x1b[?1049h");
    assert_eq!(run(&mut screen, b"\x1bc"), [Effect::Reset]);
    assert!(!screen.buffer().alternate());
    assert!(screen.title().is_empty());
    assert_eq!(row(&screen, 0), "      ");
}

#[test]
fn insert_mode_wraps_before_opening_two_physical_columns() {
    let mut screen = terminal(2, 4);
    run(&mut screen, "ABCD\x1b[2;1H1234\x1b[1;4HD\x1b[4h日");
    assert_eq!(row(&screen, 0), "ABCD");
    assert_eq!(row(&screen, 1), "日12");
    assert_eq!(
        screen.buffer().cell(1, 1).unwrap().width,
        Width::Continuation
    );
}

#[test]
fn receive_work_error_retains_the_printed_prefix_and_checks_mutations_first() {
    let mut screen = terminal(2, 4);
    let result = apply(
        &mut screen,
        b"ABCDE",
        &mut Budget {
            remaining: 8,
            ..Budget::default()
        },
    );
    assert_eq!(result, [Err(ApplyError::Work(WorkLimit { changed: true }))]);
    assert_eq!(row(&screen, 0), "AB  ");
    let result = apply(
        &mut screen,
        b"\x1b[?1;3h",
        &mut Budget {
            remaining: 1,
            ..Budget::default()
        },
    );
    assert_eq!(
        result,
        [Err(ApplyError::Work(WorkLimit { changed: false }))]
    );
    assert!(!screen.modes().application_cursor);
    assert_eq!(row(&screen, 0), "AB  ");
    run(&mut screen, b"\x1b[2;1H");
    assert_eq!(
        apply(
            &mut screen,
            b"\n",
            &mut Budget {
                remaining: 1,
                ..Budget::default()
            }
        ),
        [Err(ApplyError::Work(WorkLimit { changed: false }))]
    );
    assert_eq!(screen.buffer().history_len(), 0);
    assert_eq!(
        apply(
            &mut screen,
            b"\t",
            &mut Budget {
                remaining: 1,
                ..Budget::default()
            }
        ),
        [Err(ApplyError::Work(WorkLimit { changed: false }))]
    );
    assert_cursor(&screen, 1, 0);
}

#[test]
fn hidden_primary_resize_keeps_the_translated_cursor_on_return() {
    let mut screen = terminal(4, 7);
    run(&mut screen, b"\x1b[4;2HZ\x1b[36m\x1b[?1049h");
    assert!(screen.resize(Size::new(2, 7).unwrap()));
    assert!(screen.resize(Size::new(4, 7).unwrap()));
    run(&mut screen, b"\x1b[33m\x1b[?1049lQ");
    assert_eq!(row(&screen, 1), " ZQ    ");
    assert_cursor(&screen, 1, 3);
    assert_eq!(
        screen.buffer().cell(1, 2).unwrap().style.foreground,
        Color::Indexed(6)
    );
}

#[test]
fn decomposed_japanese_diacritics_combine_without_shifting_columns() {
    let mut screen = terminal(1, 8);
    run(&mut screen, "か\u{3099}は\u{309a}X");
    assert_eq!(screen.buffer().cell(0, 0).unwrap().combining, ['\u{3099}']);
    assert_eq!(screen.buffer().cell(0, 2).unwrap().combining, ['\u{309a}']);
    assert_eq!(screen.buffer().cell(0, 4).unwrap().scalar, Some('X'));
    assert_cursor(&screen, 0, 5);
}

#[test]
fn unknown_and_redundant_modes_do_not_issue_display_changes() {
    let mut screen = terminal(2, 6);
    assert_eq!(
        run(
            &mut screen,
            b"\x1b[?9999h\x1b[9999l\x1b[?7h\x1b[4l\x1b[?1049l"
        ),
        [
            Effect::None,
            Effect::None,
            Effect::None,
            Effect::None,
            Effect::None
        ],
    );
    assert_eq!(
        run(&mut screen, b"\x1b[?1h\x1b[4h"),
        [Effect::Changed, Effect::Changed]
    );
}

#[test]
fn reply_debug_does_not_project_wire_bytes() {
    let mut screen = terminal(2, 6);
    let reply = run(&mut screen, b"\x1b[2;4H\x1b[6n").pop().unwrap();
    assert_eq!(format!("{reply:?}"), "Reply(<redacted>)");
    assert_eq!(reply, Effect::Reply(b"\x1b[2;4R".to_vec()));
}

#[test]
fn zero_cell_work_rejects_simple_c0_before_cursor_changes() {
    let mut screen = terminal(2, 6);
    run(&mut screen, b"ABC");
    for byte in [0x08, b'\r', b'\n', b'\t'] {
        let mut budget = Budget {
            remaining: 0,
            ..Budget::default()
        };
        assert_eq!(
            apply(&mut screen, &[byte], &mut budget),
            [Err(ApplyError::Work(WorkLimit { changed: false }))]
        );
        assert_cursor(&screen, 0, 3);
    }
}

#[test]
fn dec_graphics_advance_one_cell_and_leave_unicode_width_unchanged() {
    let mut screen = terminal(3, 4);
    let replies = run(&mut screen, b"\x1b(0lq\x1b)0\x0ek\x0f\x1b(BX\x1b[6n");
    assert_eq!(replies.last(), Some(&Effect::Reply(b"\x1b[1;4R".to_vec())));
    assert_eq!(row(&screen, 0), "┌─┐X");
    assert!(
        screen
            .buffer()
            .row(0)
            .unwrap()
            .all(|cell| cell.width == Width::Single)
    );
    run(&mut screen, "日┌");
    assert_eq!(screen.buffer().cell(1, 0).unwrap().width, Width::Wide);
    assert_eq!(screen.buffer().cell(1, 2).unwrap().width, Width::Wide);
    run(&mut screen, b"\x1b(A#");
    assert_eq!(screen.buffer().cell(2, 0).unwrap().scalar, Some('£'));
    assert_eq!(screen.buffer().cell(2, 0).unwrap().width, Width::Single);
}

#[test]
fn relative_cursor_motion_respects_the_relevant_margin_with_origin_off() {
    let mut screen = terminal(9, 5);
    run(&mut screen, b"\x1b[3;6r");
    for (input, row, column) in [
        (b"\x1b[4;3H\x1b[8A".as_slice(), 2, 2),
        (b"\x1b[4;3H\x1b[8B", 5, 2),
        (b"\x1b[2;3H\x1b[8A", 0, 2),
        (b"\x1b[8;3H\x1b[8B", 8, 2),
        (b"\x1b[4;3H\x1b[8E", 5, 0),
        (b"\x1b[4;3H\x1b[8F", 2, 0),
    ] {
        run(&mut screen, input);
        assert_cursor(&screen, row, column);
    }
}

#[test]
fn invalid_scroll_margins_have_no_effect_on_existing_state() {
    let mut screen = terminal(9, 5);
    run(&mut screen, b"\x1b[3;6r\x1b[4;3H");
    let bounds = screen.buffer().margins();
    for invalid in [
        b"\x1b[2;2r".as_slice(),
        b"\x1b[7;1r",
        b"\x1b[10;10r",
        b"\x1b[2:3;6r",
        b"\x1b[2;3;4r",
    ] {
        assert_eq!(run(&mut screen, invalid), [Effect::None]);
        assert_eq!(screen.buffer().margins(), bounds);
        assert_cursor(&screen, 3, 2);
    }
    assert_eq!(run(&mut screen, b"\x1b[1;10r"), [Effect::Changed]);
    assert_eq!(screen.buffer().margins(), (0, 8));
    run(&mut screen, b"\x1b[3;6r\x1b[4;1H");
    assert_eq!(run(&mut screen, b"\x1b[r"), [Effect::Changed]);
    assert_eq!(screen.buffer().margins(), (0, 8));
    assert_cursor(&screen, 0, 0);
}

#[test]
fn device_attributes_report_the_vt220_class_and_implemented_capabilities() {
    let mut screen = terminal(24, 80);
    run(&mut screen, b"\x1b[?3h");
    assert!(screen.modes().columns_132);
    assert_eq!(screen.buffer().size().columns(), 80);
    assert_eq!(
        run(&mut screen, b"\x1b[c\x1b[0c\x1b[>c\x1b[>0c"),
        [
            Effect::Reply(b"\x1b[?62;22c".to_vec()),
            Effect::Reply(b"\x1b[?62;22c".to_vec()),
            Effect::Reply(b"\x1b[>1;0;0c".to_vec()),
            Effect::Reply(b"\x1b[>1;0;0c".to_vec()),
        ]
    );
    assert_eq!(
        run(&mut screen, b"\x1b[1c\x1b[>5c\x1b[>:c"),
        [Effect::None, Effect::None, Effect::None]
    );
}
