//! Public screen READ consumers generate full logical records and commit only after all subsequent work succeeds.
use ts5250_tn5250::{
    datastream::{
        DisplayConfig, DisplayState, apply::Progress, effects::Effect, error::DisplayError,
        limits::DisplayLimits,
    },
    protocol::gds::{RecordOptions, build_record, parse_record},
    screen::limits::ScreenLimits,
    terminal_type::ScreenSize,
};
/// Every command goes through the ordinary native GDS parser.
fn record(op: u8, body: &[u8]) -> Vec<u8> {
    build_record(op, body, RecordOptions::default()).unwrap()
}
/// Synthetic local byte input has no host/user provenance.
fn state(alternate: bool) -> DisplayState {
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size27x132,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    s.apply_record(&record(
        2,
        if alternate {
            &[4, 32, 0][..]
        } else {
            &[4, 64][..]
        },
    ))
    .unwrap();
    s
}
/// Only actual send effects have a complete protocol body.
fn bodies(effects: &[Effect]) -> Vec<Vec<u8>> {
    effects
        .iter()
        .filter_map(|e| {
            if let Effect::SendRecord(bytes) = e {
                let p = parse_record(bytes.as_slice()).unwrap();
                assert_eq!(p.flag2, 128);
                Some(p.data.to_vec())
            } else {
                None
            }
        })
        .collect()
}
/// All six public consumers preserve literal FF and structural row bytes without transport escaping.
#[test]
fn all_screen_consumers_cover_both_geometries_and_logical_ff() {
    for alternate in [false, true] {
        let (rows, cols) = if alternate { (27, 132) } else { (24, 80) };
        for kind in [0x62, 0x64, 0x66, 0x68, 0x6a, 0x6c] {
            let mut s = state(alternate);
            s.apply_record(&record(2, &[4, 17, 0, 0, 17, 1, 1, 16, 0, 1, 255]))
                .unwrap();
            let a = s.apply_record(&record(2, &[4, kind])).unwrap();
            let b = bodies(&a.effects);
            assert_eq!(b.len(), 1);
            let body = &b[0];
            match kind {
                0x62 | 0x66 => {
                    assert_eq!(body.len(), rows * cols);
                    assert_eq!(body[0], 255);
                    assert!(body[1..].iter().all(|&b| b == 0));
                }
                0x64 | 0x68 => {
                    assert_eq!(body.len(), rows + 1);
                    assert!(body.iter().all(|&b| b == 255));
                }
                0x6a => {
                    assert_eq!(body.len(), 5 + rows * (5 + cols));
                    assert_eq!(&body[..11], &[0, 0, 0, 0, 0, 1, 0, cols as u8, 0, 0, 255]);
                }
                0x6c => {
                    assert_eq!(body.len(), 5 + rows * 6 + 1 + cols);
                    assert_eq!(&body[..12], &[0, 0, 0, 0, 0, 1, 0, 2, 0, 0, 255, 255]);
                }
                _ => unreachable!(),
            }
        }
    }
}
/// A later WTD changes only later replies; GDS8/13..17 use the same commands and retain their own incoming opcode.
#[test]
fn screen_replies_preserve_command_time_and_extended_gds_context() {
    for opcode in [8, 13, 14, 15, 16, 17] {
        let mut s = state(false);
        s.apply_record(&record(2, &[4, 17, 0, 0, 17, 1, 2, 193]))
            .unwrap();
        let a = s
            .apply_record(&record(
                opcode,
                &[4, 0x62, 4, 17, 0, 0, 17, 1, 2, 194, 4, 0x62],
            ))
            .unwrap();
        let b = bodies(&a.effects);
        assert_eq!(b.len(), 2);
        assert_eq!((b[0][1], b[1][1]), (193, 194));
        for e in a.effects.iter() {
            if let Effect::SendRecord(bytes) = e {
                assert_eq!(parse_record(bytes.as_slice()).unwrap().opcode, opcode);
            }
        }
        let before = s
            .screen(&ScreenLimits::default())
            .unwrap()
            .text(&ScreenLimits::default())
            .unwrap();
        assert!(matches!(
            s.apply_record(&record(opcode, &[4, 0x62, 4, 0xff])),
            Err(DisplayError::UnsupportedFeature(_))
        ));
        assert_eq!(
            s.screen(&ScreenLimits::default())
                .unwrap()
                .text(&ScreenLimits::default())
                .unwrap(),
            before
        );
    }
}
/// The prefix reply is delivered once; acknowledgement emits only commands remaining after the blocked WTD.
#[test]
fn suspended_screen_prefix_is_not_replayed_and_later_failure_is_atomic() {
    let mut s = state(false);
    s.apply_record(&record(2, &[4, 17, 0, 0, 17, 1, 2, 193]))
        .unwrap();
    let a = s
        .apply_record(&record(
            2,
            &[4, 0x62, 4, 0x21, 195, 4, 17, 0, 0, 17, 1, 2, 194, 4, 0x62],
        ))
        .unwrap();
    assert_eq!(a.progress, Progress::AwaitingMessageAck);
    assert_eq!(bodies(&a.effects).len(), 1);
    assert_eq!(bodies(&a.effects)[0][1], 193);
    let b = s.acknowledge_message().unwrap();
    assert_eq!(b.progress, Progress::Complete);
    assert_eq!(bodies(&b.effects).len(), 1);
    assert_eq!(bodies(&b.effects)[0][1], 194);
    let mut s = state(false);
    let a = s
        .apply_record(&record(
            2,
            &[4, 0x62, 4, 0x21, 195, 4, 17, 0, 0, 194, 4, 0xff],
        ))
        .unwrap();
    assert_eq!(a.progress, Progress::AwaitingMessageAck);
    let before = s
        .screen(&ScreenLimits::default())
        .unwrap()
        .text(&ScreenLimits::default())
        .unwrap();
    let first = s.acknowledge_message().unwrap_err();
    assert!(matches!(first, DisplayError::ContinuationFailed { .. }));
    assert_eq!(s.acknowledge_message().unwrap_err(), first);
    assert_eq!(
        s.screen(&ScreenLimits::default())
            .unwrap()
            .text(&ScreenLimits::default())
            .unwrap(),
        before
    );
}
/// Both reply allocation and final projection remain transactional; no caller receives an earlier successful body on Err.
#[test]
fn screen_reply_resource_failures_preserve_published_state() {
    for limits in [
        DisplayLimits {
            max_reply_bytes: 1929,
            ..Default::default()
        },
        DisplayLimits {
            max_effects: 1,
            ..Default::default()
        },
    ] {
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            limits,
        )
        .unwrap();
        let before = s
            .screen(&ScreenLimits::default())
            .unwrap()
            .text(&ScreenLimits::default())
            .unwrap();
        let body = if limits.max_effects == 1 {
            &[4, 17, 0, 0, 193, 4, 0x62, 4, 0x62][..]
        } else {
            &[4, 17, 0, 0, 193, 4, 0x62][..]
        };
        assert!(matches!(
            s.apply_record(&record(2, body)),
            Err(DisplayError::Limit { .. })
        ));
        assert_eq!(
            s.screen(&ScreenLimits::default())
                .unwrap()
                .text(&ScreenLimits::default())
                .unwrap(),
            before
        );
    }
}
/// Protocol replies use the private Host owner, while caller publication and diagnostic formatting remain masked.
#[test]
fn hidden_field_wire_reply_is_owned_and_debug_stays_redacted() {
    let mut s = state(false);
    s.apply_record(&record(
        2,
        &[
            4, 17, 0, 0, 17, 1, 2, 29, 72, 0, 39, 0, 4, 193, 194, 195, 196,
        ],
    ))
    .unwrap();
    let a = s.apply_record(&record(2, &[4, 0x62])).unwrap();
    let body = bodies(&a.effects);
    assert_eq!(&body[0][2..6], &[193, 194, 195, 196]);
    assert!(
        !a.screen
            .text(&ScreenLimits::default())
            .unwrap()
            .contains("ABCD")
    );
    let debug = format!("{a:?}");
    assert!(!debug.contains("ABCD"));
    assert!(!debug.contains("193, 194, 195, 196"));
}

fn print_row(body: &[u8], target: u8) -> (&[u8], &[u8]) {
    let mut at = 5;
    loop {
        let [row, total_hi, total_lo, grid_hi, grid_lo] =
            <[u8; 5]>::try_from(&body[at..at + 5]).unwrap();
        let length = usize::from(u16::from_be_bytes([total_hi, total_lo]));
        let grid = usize::from(u16::from_be_bytes([grid_hi, grid_lo]));
        let payload = &body[at + 5..at + 5 + length];
        if row == target {
            return payload.split_at(grid);
        }
        assert!(row < target);
        at += 5 + length;
    }
}

#[test]
fn print_reads_include_the_pointer_marker_in_both_screen_sizes() {
    use ts5250_tn5250::datastream::input::{InputAction, PointerButton, PointerPhase};

    for alternate in [false, true] {
        let mut s = state(alternate);
        s.apply_record(&record(
            2,
            &[
                4, 0x11, 0, 8, 0x15, 0, 11, 0xd9, 0x55, 0, 0, 0, 0xd0, 1, 5, 0x31,
            ],
        ))
        .unwrap();
        let coincident = print_stroke([0, 5, 10, 1, 1, 1, 1]);
        s.apply_record(&record(2, &coincident)).unwrap();
        s.input(InputAction::Pointer {
            row: 4,
            column: 9,
            button: PointerButton::Left,
            phase: PointerPhase::Press,
            shifted: false,
        })
        .unwrap();
        for kind in [0x6a, 0x6c] {
            let printed = s.apply_record(&record(2, &[4, kind])).unwrap();
            let replies = bodies(&printed.effects);
            let (grid, _) = print_row(&replies[0], 4);
            assert_eq!(
                grid,
                [
                    0x2b, 0xfd, 6, 0, 0, 0x80, 10, 11, 0x2b, 0xfd, 6, 0, 0, 0x40, 10, 11
                ]
            );
        }
    }
}

#[test]
fn extended_print_places_grid_before_text_and_nls() {
    use ts5250_tn5250::datastream::input::{InputAction, PointerButton, PointerPhase};

    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    s.apply_record(&record(
        2,
        &[
            4, 0x11, 0, 8, 0x11, 2, 5, 0x12, 5, 0x81, 0x10, 0, 2, 0x42, 0x81, 0x12, 5, 0x80, 0x15,
            0, 11, 0xd9, 0x55, 0, 0, 0, 0xd0, 1, 5, 0x31,
        ],
    ))
    .unwrap();
    s.input(InputAction::Pointer {
        row: 2,
        column: 4,
        button: PointerButton::Left,
        phase: PointerPhase::Press,
        shifted: false,
    })
    .unwrap();
    let result = s.apply_record(&record(2, &[4, 0x6c])).unwrap();
    let replies = bodies(&result.effects);
    let (grid, text) = print_row(&replies[0], 2);
    assert_eq!(
        grid,
        [
            0x2b, 0xfd, 6, 0, 0, 0x80, 5, 6, 0x2b, 0xfd, 6, 0, 0, 0x40, 5, 6
        ]
    );
    assert_eq!(
        text,
        [0, 0, 0, 0, 0x10, 5, 0x81, 0x42, 0x81, 0x10, 5, 0x80, 0xff]
    );
}

fn print_stroke(operands: [u8; 7]) -> Vec<u8> {
    let [direction, row, column, width, depth, repeats, step] = operands;
    let mut wtd = vec![
        4, 0x11, 0, 0, 0x15, 0, 22, 0xd9, 0x60, 1, 0x20, 0, 0x20, 0, 4, 0,
    ];
    wtd.extend([
        11, direction, 0, row, column, width, depth, 0xff, 0xff, repeats, step,
    ]);
    wtd
}

#[test]
fn print_rows_keep_row_zero_and_unsigned_dense_columns() {
    for alternate in [false, true] {
        let columns = if alternate { 132u8 } else { 80 };
        let mut s = state(alternate);
        for line in [
            print_stroke([0, 1, 1, 2, 1, 1, 1]),
            print_stroke([2, 1, 5, 1, 1, 1, 1]),
            print_stroke([2, 2, 1, 1, 1, columns, 1]),
            // The horizontal endpoint at the last column is the column itself.
            print_stroke([0, 2, columns - 1, 2, 1, 1, 1]),
        ] {
            s.apply_record(&record(2, &line)).unwrap();
        }
        for kind in [0x6a, 0x6c] {
            let printed = s.apply_record(&record(2, &[4, kind])).unwrap();
            let replies = bodies(&printed.effects);
            let (top, terminator) = print_row(&replies[0], 0);
            assert_eq!(
                top,
                [
                    0x2b, 0xfd, 6, 0, 0, 0x80, 1, 3, 0x2b, 0xfd, 5, 0, 0, 0x40, 5
                ]
            );
            assert_eq!(terminator, if kind == 0x6a { &[][..] } else { &[0xff] });
            let (next, _) = print_row(&replies[0], 1);
            assert_eq!(
                &next[..8],
                &[0x2b, 0xfd, 6, 0, 0, 0x80, columns - 1, columns]
            );
            assert_eq!(&next[8..14], &[0x2b, 0xfd, columns + 4, 0, 0, 0x40]);
            assert_eq!(next[14..], (1..=columns).collect::<Vec<u8>>());
        }
    }
}

#[test]
fn grid_print_reply_limit_rejects_the_whole_record() {
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits {
            max_reply_bytes: 2055,
            ..DisplayLimits::default()
        },
    )
    .unwrap();
    let plain = s.apply_record(&record(2, &[4, 0x40, 4, 0x6a])).unwrap();
    assert_eq!(bodies(&plain.effects)[0].len(), 2045);
    let grid = print_stroke([0, 1, 1, 2, 1, 1, 1]);
    s.apply_record(&record(2, &grid)).unwrap();
    let before = s.apply_record(&record(2, &[4, 0x62])).unwrap();
    let attempt = [4, 0x11, 0, 0, 0x11, 2, 2, 0xc1, 4, 0x6a];
    let error = s.apply_record(&record(2, &attempt)).unwrap_err();
    assert!(
        matches!(
            error,
            DisplayError::Limit {
                resource: ts5250_tn5250::datastream::error::DisplayResource::ReplyBytes,
                ..
            }
        ),
        "{error:?}"
    );
    let retry = s.apply_record(&record(2, &[4, 0x62])).unwrap();
    assert_eq!(bodies(&retry.effects), bodies(&before.effects));
}

#[test]
fn print_reads_include_push_button_edges() {
    let mut s = state(false);
    let button = [
        4, 0x11, 0, 8, 0x11, 8, 14, 0x15, 0, 28, 0xd9, 0x50, 0, 0, 0, 0x41, 0x20, 0, 0, 0, 0, 5, 1,
        1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc2, 0xc3,
    ];
    let setup = s.apply_record(&record(2, &button)).unwrap();
    assert_eq!(setup.screen.selections().len(), 1);
    let output = s.apply_record(&record(2, &[4, 0x6a])).unwrap();
    let replies = bodies(&output.effects);
    let (grid, _) = print_row(&replies[0], 7);
    assert_eq!(
        grid,
        [
            0x2b, 0xfd, 6, 0, 0, 0x80, 15, 20, 0x2b, 0xfd, 6, 0, 0, 0x40, 15, 20
        ]
    );
}

fn highlighted_field(row: u8, ffw: u16, attribute: u8, controls: &[u8]) -> Vec<u8> {
    let mut body = vec![0x11, row, 8, 0x1d];
    body.extend(ffw.to_be_bytes());
    body.extend(controls);
    body.extend([attribute, 0, 4, 0xc1, 0xc2, 0xc3, 0xc4]);
    body
}

#[test]
fn highlighted_field_follows_host_and_local_focus_in_screen_reads() {
    use ts5250_tn5250::datastream::input::{InputAction, InputKey};

    for alternate in [false, true] {
        let mut s = state(alternate);
        let columns = if alternate { 132 } else { 80 };
        let log = [
            &[4, 0x11, 0, 8][..],
            &highlighted_field(2, 0x4800, 0x20, &[0x89, 0x0d]),
            &highlighted_field(3, 0x4800, 0x20, &[0x89, 0x2d]),
            &[0x13, 2, 10, 4, 0x62],
        ]
        .concat();
        let opened = s.apply_record(&record(2, &log)).unwrap();
        assert_eq!(bodies(&opened.effects)[0][columns + 7], 0x2d);
        let screen = opened.screen.snapshot(&ScreenLimits::default()).unwrap();
        assert_eq!(screen.cells()[columns + 8].attribute.raw(), 0x2d);

        let next = s.input(InputAction::Key(InputKey::Tab)).unwrap();
        let screen = next
            .applied
            .screen
            .snapshot(&ScreenLimits::default())
            .unwrap();
        assert_eq!(screen.cells()[columns + 8].attribute.raw(), 0x20);
        assert_eq!(screen.cells()[columns * 2 + 8].attribute.raw(), 0x20);
        let moved = s
            .apply_record(&record(2, &[4, 0x11, 0, 8, 0x14, 2, 10, 4, 0x66]))
            .unwrap();
        assert_eq!(bodies(&moved.effects)[0][columns + 7], 0x2d);
    }
}

#[test]
fn continued_highlight_uses_the_head_and_keeps_the_declared_mask() {
    use ts5250_tn5250::{datastream::input::InputAction, screen::model::PublicContent};
    for alternate in [false, true] {
        let columns = if alternate { 132 } else { 80 };
        let mut s = state(alternate);
        let input = [
            &[4, 0x11, 0, 8][..],
            &highlighted_field(2, 0x4800, 0x27, &[0x86, 1, 0x89, 0x0d]),
            &highlighted_field(3, 0x4800, 0x20, &[0x86, 2]),
            &[0x13, 1, 10],
        ]
        .concat();
        s.apply_record(&record(2, &input)).unwrap();
        let focused = s.input(InputAction::MoveTo { row: 2, column: 9 }).unwrap();
        let snap = focused
            .applied
            .screen
            .snapshot(&ScreenLimits::default())
            .unwrap();
        assert!(matches!(
            snap.cells()[columns + 8].content,
            PublicContent::Blank
        ));
        let printed = s.apply_record(&record(2, &[4, 0x62])).unwrap();
        let bodies = bodies(&printed.effects);
        assert_eq!(bodies[0][columns + 7], 0x2d);
        assert_eq!(bodies[0][columns * 2 + 7], 0x2d);
        s.input(InputAction::MoveTo { row: 3, column: 9 }).unwrap();
        let read = s.apply_record(&record(2, &[4, 0x62])).unwrap();
        let [Effect::SendRecord(reply)] = read.effects.as_ref() else {
            panic!("one logical reply required");
        };
        let body = parse_record(reply.as_slice()).unwrap().data;
        assert_eq!(body[columns + 7], 0x27);
        assert_eq!(body[columns * 2 + 7], 0x20);
    }
}

#[test]
fn hidden_io_caret_preserves_the_entry_column_for_arrows() {
    use ts5250_tn5250::datastream::input::{InputAction, InputKey, InputOutcome};

    for alternate in [false, true] {
        let mut s = state(alternate);
        let columns = if alternate { 132 } else { 80 };
        let declaration = [
            &[4, 0x11, 0, 8][..],
            &highlighted_field(2, 0x4600, 0x20, &[0x89, 0x2d]),
            &[0x13, 1, 10],
        ]
        .concat();
        s.apply_record(&record(2, &declaration)).unwrap();
        for (key, expected) in [
            (InputKey::Left, columns + 6),
            (InputKey::Right, columns + 13),
            (InputKey::Up, 10),
            (InputKey::Down, columns * 2 + 10),
        ] {
            let focused = s
                .input(InputAction::MoveTo { row: 1, column: 10 })
                .unwrap()
                .applied
                .status;
            assert_eq!(focused.cursor, columns + 8);
            assert!(!focused.cursor_visible);
            assert_eq!(s.input_status(), focused);
            let moved = s.input(InputAction::Key(key)).unwrap();
            assert_eq!(moved.outcome, InputOutcome::Accepted);
            assert_eq!(moved.applied.status.cursor, expected);
            assert!(moved.applied.status.cursor_visible);
        }
    }
}

#[test]
fn window_error_moves_the_cursor_without_replacing_hidden_field_focus() {
    use ts5250_tn5250::datastream::input::{InputAction, InputKey};

    let mut s = state(false);
    let declaration = [
        &[4, 0x11, 0, 8][..],
        &highlighted_field(2, 0x4600, 0x20, &[0x89, 0x2d]),
        &[0x13, 2, 11],
    ]
    .concat();
    let focused = s.apply_record(&record(2, &declaration)).unwrap();
    assert_eq!(focused.status.cursor, 88);
    assert!(!focused.status.cursor_visible);
    let error = s
        .apply_record(&record(2, &[4, 0x22, 1, 1, 0x13, 4, 11, 0xc1]))
        .unwrap();
    assert_eq!(error.status.cursor, 250);
    assert!(!error.status.cursor_visible);
    let reset = s.input(InputAction::Key(InputKey::Reset)).unwrap();
    assert!(!reset.applied.status.cursor_visible);
    let active = s.apply_record(&record(2, &[4, 0x62])).unwrap();
    assert_eq!(bodies(&active.effects)[0][87], 0x2d);
    let moved = s.input(InputAction::Key(InputKey::Up)).unwrap();
    assert!(moved.applied.status.cursor_visible);
    assert_eq!(moved.applied.status.cursor, 10);
    let focused = s
        .apply_record(&record(2, &[4, 0x11, 0, 8, 0x14, 2, 11]))
        .unwrap();
    assert_eq!(focused.status.cursor, 88);
    assert!(!focused.status.cursor_visible);
}

#[test]
fn hidden_continued_caret_uses_the_head_and_the_entered_segment() {
    use ts5250_tn5250::datastream::input::{InputAction, InputKey};

    let mut s = state(false);
    let declaration = [
        &[4, 0x11, 0, 8][..],
        &highlighted_field(2, 0x4600, 0x20, &[0x86, 1, 0x89, 0x2d]),
        &highlighted_field(3, 0x4600, 0x20, &[0x86, 2]),
        &[0x13, 1, 10],
    ]
    .concat();
    s.apply_record(&record(2, &declaration)).unwrap();
    let focused = s.input(InputAction::MoveTo { row: 2, column: 10 }).unwrap();
    assert_eq!(focused.applied.status.cursor, 88);
    assert!(!focused.applied.status.cursor_visible);
    let read = s.apply_record(&record(2, &[4, 0x62])).unwrap();
    assert_eq!(bodies(&read.effects)[0][87], 0x2d);
    assert_eq!(bodies(&read.effects)[0][167], 0x2d);
    let exited = s.input(InputAction::Key(InputKey::Down)).unwrap();
    assert_eq!(exited.applied.status.cursor, 250);
    assert!(exited.applied.status.cursor_visible);
}
