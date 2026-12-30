//! Real immediate field consumers return logical GDS at their command point; no network or source process is involved.
use ts5250_tn5250::{
    aid_keys::AidKey,
    datastream::{
        DisplayConfig, DisplayState,
        effects::Effect,
        error::DisplayError,
        input::{InputAction, PointerButton, PointerPhase},
        limits::DisplayLimits,
    },
    protocol::gds::{RecordOptions, build_record, parse_record},
    screen::{grid::GridDirection, limits::ScreenLimits, model::PublicContent},
    terminal_type::ScreenSize,
};
/// Production parsing creates the initial modified non-Unicode field and cursor.
fn state() -> DisplayState {
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    s.apply_record(&record(
        2,
        &[
            4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 72, 0, 32, 0, 4, 193, 0, 194, 0, 19, 1, 3,
        ],
    ))
    .unwrap();
    s
}
/// GDS wrapping is the wire owner's operation, not a test's handwritten header.
fn record(op: u8, body: &[u8]) -> Vec<u8> {
    build_record(op, body, RecordOptions::default()).unwrap()
}
/// Observe only deliberately returned synthetic wire bytes; Screen never exposes private raw data.
fn replies(effects: &[Effect]) -> Vec<Vec<u8>> {
    effects
        .iter()
        .filter_map(|e| {
            if let Effect::SendRecord(bytes) = e {
                Some(bytes.as_slice().to_vec())
            } else {
                None
            }
        })
        .collect()
}
/// GDS6/7 and inline72/83 are real consumers, before later WTD changes the final published screen.
#[test]
fn field_replies_are_emitted_at_immediate_points_before_later_writes() {
    for (op, command) in [(6, None), (7, None), (2, Some(0x72)), (2, Some(0x83))] {
        let mut s = state();
        let mut body = Vec::new();
        if let Some(command) = command {
            body.extend_from_slice(&[4, command]);
        }
        body.extend_from_slice(&[4, 17, 0, 0, 17, 1, 3, 195]);
        let applied = s.apply_record(&record(op, &body)).unwrap();
        let packets = replies(&applied.effects);
        assert_eq!(packets.len(), 1);
        let parsed = parse_record(&packets[0]).unwrap();
        assert_eq!(parsed.opcode, op);
        assert_eq!(parsed.flag2, 128);
        assert_eq!(
            parsed.data,
            if matches!(op, 7) || command == Some(0x83) {
                &[1, 3, 0, 17, 1, 3, 193, 0, 194][..]
            } else {
                &[1, 3, 0, 193, 64, 194, 64][..]
            }
        );
        assert!(matches!(
            applied
                .screen
                .snapshot(&ScreenLimits::default())
                .unwrap()
                .cells()[2]
                .content,
            PublicContent::Glyph { ch: 'C', .. }
        ));
        let debug = format!("{applied:?}");
        assert!(!debug.contains("ABC"));
    }
}
/// Normal immediate stays latched, alternate immediate clears through its actual reply path.
#[test]
fn immediate_latches_control_real_record_count() {
    for (command, expected) in [(0x72, 1), (0x83, 2)] {
        let mut s = state();
        let a = s
            .apply_record(&record(2, &[4, command, 4, command]))
            .unwrap();
        assert_eq!(replies(&a.effects).len(), expected);
    }
}
/// Unknown/unimplemented FCWs (such as 0x80 Field Resequencing and 0x84 used by SEU) are consumed safely,
/// while an unsupported command after an earlier reply still rolls back the entire uncommitted transaction.
#[test]
fn later_unsupported_command_discards_uncommitted_reply_and_latch() {
    for (fcw, operand) in [(0x80, 0), (0x84, 0)] {
        let mut s = state();
        s.apply_record(&record(
            2,
            &[4, 0x72, 4, 17, 0, 0, 29, 64, 0, fcw, operand, 32, 0, 4],
        ))
        .unwrap();
    }
    let mut s = state();
    let before = s
        .screen(&ScreenLimits::default())
        .unwrap()
        .text(&ScreenLimits::default())
        .unwrap();
    let result = s.apply_record(&record(2, &[4, 0x72, 4, 0xff]));
    assert!(matches!(result, Err(DisplayError::UnsupportedFeature(_))));
    assert_eq!(
        s.screen(&ScreenLimits::default())
            .unwrap()
            .text(&ScreenLimits::default())
            .unwrap(),
        before
    );
    let a = s.apply_record(&record(2, &[4, 0x72])).unwrap();
    assert_eq!(replies(&a.effects).len(), 1);
}
/// Logical payload and header FF stay unescaped; the Telnet owner is still the only escape/EOR writer.
#[test]
fn field_reply_contains_exact_logical_ff_without_telnet_suffix() {
    let mut s = state();
    s.apply_record(&record(2, &[4, 17, 0, 0, 17, 1, 3, 16, 0, 1, 255]))
        .unwrap();
    let a = s.apply_record(&record(2, &[4, 0x72])).unwrap();
    let packets = replies(&a.effects);
    let parsed = parse_record(&packets[0]).unwrap();
    assert_eq!(parsed.data[3], 255);
    assert_eq!(
        packets[0].len(),
        usize::from(u16::from_be_bytes([packets[0][0], packets[0][1]]))
    );
    assert!(!packets[0].ends_with(&[255, 239]));
}

fn hex(value: &str) -> Vec<u8> {
    let (pairs, remainder) = value.as_bytes().as_chunks::<2>();
    assert!(remainder.is_empty());
    pairs
        .iter()
        .map(|b| u8::from_str_radix(str::from_utf8(b).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn continued_reads_follow_the_acs_chain_payloads_and_capacity_boundaries() {
    let vectors = include_str!("data/display-continued-reads.txt");
    assert_eq!(vectors.lines().count(), 176);
    for line in vectors.lines() {
        let mut parts = line.split_whitespace();
        let name = parts.next().unwrap();
        let ccsid = parts.next().unwrap().parse().unwrap();
        let alternate = match parts.next() {
            Some("2") => ScreenSize::Size24x80,
            Some("5") => ScreenSize::Size27x132,
            _ => panic!("unknown geometry for {name}"),
        };
        let mut commands = parts.next().unwrap().split(',');
        let last = commands.next_back().unwrap();
        let expected = parts.next().unwrap();
        let mut state =
            DisplayState::new(DisplayConfig { ccsid, alternate }, DisplayLimits::default())
                .unwrap();
        for prefix in commands {
            let result = state.apply_record(&record(2, &hex(prefix))).unwrap();
            assert!(result.effects.is_empty(), "{name}");
        }
        let result = state.apply_record(&record(2, &hex(last)));
        if expected == "capacity" {
            assert!(matches!(result, Err(DisplayError::ReplyCapacity)), "{name}");
            continue;
        }
        let applied = result.unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let packets = replies(&applied.effects);
        assert_eq!(packets.len(), 1, "{name}");
        let data = parse_record(&packets[0]).unwrap().data;
        assert_eq!(
            &data[3..],
            if expected == "-" {
                Vec::new()
            } else {
                hex(expected)
            },
            "{name}"
        );
    }
}

#[test]
fn continued_write_data_uses_the_acs_segments_and_preserves_order_boundaries() {
    let vectors = include_str!("data/display-continued-writes.txt");
    assert_eq!(vectors.lines().count(), 64);
    for line in vectors.lines() {
        let words = line.split_whitespace().collect::<Vec<_>>();
        let [name, ccsid, model, setup, write, sense, read, expected] = words.as_slice() else {
            panic!("invalid continued write fixture");
        };
        let alternate = match *model {
            "2" => ScreenSize::Size24x80,
            "5" => ScreenSize::Size27x132,
            _ => panic!("unknown geometry for {name}"),
        };
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: ccsid.parse().unwrap(),
                alternate,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        state.apply_record(&record(2, &hex(setup))).unwrap();
        let applied = state
            .apply_record(&record(2, &hex(write)))
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        if *sense == "-" {
            assert!(applied.effects.is_empty(), "{name}");
        } else {
            let expected_sense = u32::from_str_radix(sense, 16).unwrap();
            let response =
                ts5250_tn5250::protocol::gds::build_negative_response(expected_sense).unwrap();
            assert!(
                matches!(
                    &applied.effects[..],
                    [Effect::SendRecord(packet)] if packet.as_slice() == response
                ),
                "{name}"
            );
        }
        let result = state.apply_record(&record(2, &hex(read))).unwrap();
        let packets = replies(&result.effects);
        assert_eq!(packets.len(), 1, "{name}");
        assert_eq!(
            &parse_record(&packets[0]).unwrap().data[3..],
            hex(expected),
            "{name}"
        );
    }
}

fn continued_unicode_fixture(head_unicode: bool, tail_unicode: bool, tail_len: u8) -> DisplayState {
    let mut state = state();
    let mut body = vec![4, 0x40, 4, 0x11, 0, 8];
    for (row, role, flag, len, is_unicode) in [
        (5, 1, 0x48, 8, head_unicode),
        (6, 0, 0x40, 2, false),
        (8, 2, 0x40, tail_len, tail_unicode),
    ] {
        body.extend([0x11, row, 9, 0x1d, flag, 0]);
        if role != 0 {
            body.extend([0x86, role]);
        }
        if is_unicode {
            body.extend([0x90, 4, 0x91, 0xb0]);
        }
        body.extend([0x20, 0, len]);
        if role == 0 {
            body.extend([0xc4, 0xc5]);
        }
    }
    assert!(
        state
            .apply_record(&record(2, &body))
            .unwrap()
            .effects
            .is_empty()
    );
    state
}

fn write_member_unicode(
    state: &mut DisplayState,
    row: u8,
    col: u8,
    units: &[u16],
) -> ts5250_tn5250::datastream::apply::Applied {
    let mut body = vec![
        4,
        0x11,
        0,
        8,
        0x11,
        row,
        col,
        0x15,
        0,
        u8::try_from(8 + 2 * units.len()).unwrap(),
        0xd9,
        0x54,
        0x40,
        0,
        4,
        0xb0,
    ];
    body.extend(units.iter().flat_map(|unit| unit.to_be_bytes()));
    state.apply_record(&record(2, &body)).unwrap()
}

#[test]
fn continued_unicode_reply_uses_one_td_and_keeps_explicit_nul() {
    let mut empty_child = continued_unicode_fixture(true, true, 8);
    write_member_unicode(&mut empty_child, 5, 10, &[0x0041, 0]);
    let full = empty_child.apply_record(&record(2, &[4, 0x72])).unwrap();
    let packets = replies(&full.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[3..],
        &[0, 0x41, 0, 0, 0, 0x20, 0, 0x20, 0xc4, 0xc5]
    );

    let mut state = continued_unicode_fixture(true, true, 8);
    write_member_unicode(&mut state, 5, 10, &[0x0041, 0]);
    write_member_unicode(&mut state, 8, 10, &[0x0042, 0x3042]);
    let raw = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&raw.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[3..],
        &[
            0x11, 5, 10, 0x10, 0, 12, 0, 0x41, 0, 0, 0, 0, 0, 0, 0, 0x42, 0x30, 0x42
        ]
    );
    state.apply_record(&record(2, &[4, 0x52, 0, 8])).unwrap();
    let result = state.input(InputAction::Aid(AidKey::Enter)).unwrap();
    let packets = replies(&result.applied.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[3..],
        &[
            0x11, 5, 10, 0x10, 0, 12, 0, 0x41, 0, 0, 0, 0x20, 0, 0x20, 0, 0x42, 0x30, 0x42
        ]
    );

    assert!(matches!(
        state.apply_record(&record(2, &[4, 0x72])),
        Err(DisplayError::ReplyCapacity)
    ));
    let raw_after = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let after = replies(&raw_after.effects);
    let before = replies(&raw.effects);
    assert_eq!(
        parse_record(&after[0]).unwrap().data[3..],
        parse_record(&before[0]).unwrap().data[3..]
    );
}

#[test]
fn plain_continued_reply_requires_a_lossless_unicode_fallback() {
    let mut state = continued_unicode_fixture(false, true, 8);
    write_member_unicode(&mut state, 5, 10, &[0x0041]);
    write_member_unicode(&mut state, 8, 10, &[0x0042]);
    let reply = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&reply.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[3..],
        &[0x11, 5, 10, 0xc1, 0, 0, 0, 0, 0, 0, 0, 0xc2]
    );
    write_member_unicode(&mut state, 8, 10, &[0x3042]);
    assert!(matches!(
        state.apply_record(&record(2, &[4, 0x83])),
        Err(DisplayError::ReplyCapacity)
    ));
    assert!(
        state
            .screen(&ScreenLimits::default())
            .unwrap()
            .text(&ScreenLimits::default())
            .unwrap()
            .contains('あ')
    );
}

#[test]
fn continued_unicode_keeps_an_explicit_host_ffff_through_restore_and_whole_editing() {
    use ts5250_tn5250::datastream::input::{InputKey, InputOutcome};
    let mut state = continued_unicode_fixture(true, true, 8);
    write_member_unicode(&mut state, 5, 10, &[0x0041, 0xffff, 0x0042]);
    write_member_unicode(&mut state, 8, 10, &[0x0043, 0xffff]);
    let saved = state.apply_record(&record(2, &[4, 2])).unwrap();
    let packets = replies(&saved.effects);
    let saved_body = parse_record(&packets[0]).unwrap().data;
    state.apply_record(&record(2, &[4, 0x40])).unwrap();
    state.apply_record(&record(2, saved_body)).unwrap();
    let read = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&read.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[3..],
        &[
            0x11, 5, 10, 0x10, 0, 12, 0, 0x41, 0xff, 0xff, 0, 0x42, 0, 0, 0, 0x43, 0xff, 0xff
        ]
    );
    state.apply_record(&record(2, &[4, 0x11, 0, 8])).unwrap();
    state
        .input(InputAction::MoveTo { row: 7, column: 11 })
        .unwrap();
    assert_eq!(
        state
            .input(InputAction::Key(InputKey::Delete))
            .unwrap()
            .outcome,
        InputOutcome::Accepted
    );
    let read = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&read.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[3..],
        &[
            0x11, 5, 10, 0x10, 0, 10, 0, 0x41, 0xff, 0xff, 0, 0x42, 0, 0, 0, 0x43
        ]
    );
}

#[test]
fn continued_unicode_write_checks_declared_bounds_and_whole_glyphs() {
    let mut state = continued_unicode_fixture(true, false, 4);
    let first = write_member_unicode(&mut state, 8, 10, &[0x3042]);
    assert!(first.effects.is_empty());
    for (column, parts) in [(10, &[0x3044, 0x3042, 0x3046][..]), (11, &[0x0058][..])] {
        let result = write_member_unicode(&mut state, 8, column, parts);
        let packets = replies(&result.effects);
        assert_eq!(
            parse_record(&packets[0]).unwrap().data,
            [0x10, 0x05, 0x01, 0x41]
        );
        let text = result.screen.text(&ScreenLimits::default()).unwrap();
        assert!(text.contains('あ'));
        assert!(!text.contains(['い', 'X']));
    }
}

#[test]
fn continued_ebcdic_write_uses_declared_slots_with_a_longer_unicode_return_limit() {
    let mut state = state();
    let result = state
        .apply_record(&record(
            2,
            &[
                4, 0x40, 4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x48, 0, 0x86, 1, 0x90, 4, 0x91, 0xb0,
                0x93, 12, 0x20, 0, 4, 0x11, 8, 9, 0x1d, 0x40, 0, 0x86, 2, 0x20, 0, 4, 0x11, 5, 16,
                0xe9, 0xe8, 0x11, 5, 10, 0x15, 0, 12, 0xd9, 0x54, 0x80, 0, 0xc1, 0xc2, 0xc3, 0xc4,
                0xc5, 0xc6,
            ],
        ))
        .unwrap();
    assert!(result.effects.is_empty());
    let snapshot = result.screen.snapshot(&ScreenLimits::default()).unwrap();
    for (row, col, expected) in [
        (4, 9, 'A'),
        (4, 12, 'D'),
        (4, 15, 'Z'),
        (4, 16, 'Y'),
        (7, 9, 'E'),
        (7, 10, 'F'),
    ] {
        let position = snapshot.geometry().position(row, col).unwrap();
        assert!(
            matches!(snapshot.cells()[position].content, PublicContent::Glyph { ch, .. } if ch == expected)
        );
    }
}

#[test]
fn continued_unicode_save_retains_supplementary_text_and_explicit_nul() {
    let mut state = continued_unicode_fixture(true, true, 8);
    write_member_unicode(&mut state, 5, 10, &[0x0041, 0]);
    write_member_unicode(&mut state, 8, 10, &[0xd83d, 0xde00]);
    let saved = state.apply_record(&record(2, &[4, 2])).unwrap();
    let packets = replies(&saved.effects);
    let saved_body = parse_record(&packets[0]).unwrap().data;
    state.apply_record(&record(2, &[4, 0x40])).unwrap();
    state.apply_record(&record(2, saved_body)).unwrap();
    let restored = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&restored.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[3..],
        &[
            0x11, 5, 10, 0x10, 0, 12, 0, 0x41, 0, 0, 0, 0, 0, 0, 0xd8, 0x3d, 0xde, 0x00
        ]
    );
    assert!(
        restored
            .screen
            .text(&ScreenLimits::default())
            .unwrap()
            .contains('😀')
    );
    state.apply_record(&record(2, &[4, 0x11, 0x80, 8])).unwrap();
    let erased = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&erased.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[3..],
        &[0x11, 5, 10]
    );
}

#[test]
fn unicode_fallback_is_checked_in_the_emitted_continuation_shift_context() {
    let mut state = DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    let declaration = [
        4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x48, 0, 0x86, 1, 0x82, 0x80, 0x20, 0, 8, 0x10, 0, 8, 14,
        0x45, 0x41, 0x45, 0x42, 0x45, 0x43, 0, 0x11, 8, 9, 0x1d, 0x40, 0, 0x86, 2, 0x90, 4, 0x91,
        0xb0, 0x20, 0, 8,
    ];
    state.apply_record(&record(2, &declaration)).unwrap();
    write_member_unicode(&mut state, 8, 10, &[0x0042]);
    assert!(matches!(
        state.apply_record(&record(2, &[4, 0x83])),
        Err(DisplayError::ReplyCapacity)
    ));
}

#[test]
fn continued_unicode_overwrite_uses_local_width_and_normal_departure() {
    use ts5250_tn5250::datastream::input::InputOutcome;
    let mut state = continued_unicode_fixture(true, true, 8);
    write_member_unicode(&mut state, 5, 10, &[0x0041, 0x0042, 0x0043]);
    write_member_unicode(&mut state, 8, 10, &[0x005a]);
    state
        .input(InputAction::MoveTo { row: 4, column: 12 })
        .unwrap();
    let first = state.input(InputAction::Character('D')).unwrap();
    assert_eq!(first.outcome, InputOutcome::Accepted);
    assert_eq!(first.applied.status.cursor, 5 * 80 + 9);
    state
        .input(InputAction::MoveTo { row: 7, column: 9 })
        .unwrap();
    let second = state.input(InputAction::Character('😀')).unwrap();
    assert_eq!(second.outcome, InputOutcome::Accepted);
    assert_eq!(second.applied.status.cursor, 7 * 80 + 11);
    assert!(
        second
            .applied
            .screen
            .text(&ScreenLimits::default())
            .unwrap()
            .contains('😀')
    );
    let nul = state.input(InputAction::Character('\0')).unwrap();
    assert_eq!(nul.outcome, InputOutcome::Accepted);
    let result = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&result.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[3..],
        &[
            0x11, 5, 10, 0x10, 0, 14, 0, 0x41, 0, 0x42, 0, 0x43, 0, 0x44, 0xd8, 0x3d, 0xde, 0, 0, 0
        ]
    );
}

#[test]
fn unicode_continued_field_exit_clears_the_suffix_and_follows_normal_navigation() {
    use ts5250_tn5250::datastream::input::{InputKey, InputOutcome};
    let mut state = continued_unicode_fixture(true, true, 8);
    write_member_unicode(&mut state, 5, 10, &[0x0041, 0x0042, 0x0043]);
    write_member_unicode(&mut state, 8, 10, &[0x3042, 0x005a]);
    state
        .input(InputAction::MoveTo { row: 4, column: 11 })
        .unwrap();
    let result = state.input(InputAction::Key(InputKey::FieldExit)).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(result.applied.status.cursor, 5 * 80 + 9);
    let text = result
        .applied
        .screen
        .text(&ScreenLimits::default())
        .unwrap();
    assert!(text.contains("AB"));
    assert!(!text.contains(['あ', 'Z']));
    let read = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&read.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[3..],
        &[0x11, 5, 10, 0x10, 0, 4, 0, 0x41, 0, 0x42]
    );
}

#[test]
fn unicode_continued_word_wrap_preserves_real_nul_and_uses_effective_widths() {
    use ts5250_tn5250::datastream::input::InputOutcome;
    let mut state = state();
    state
        .apply_record(&record(
            2,
            &[
                4, 0x40, 4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x40, 0, 0x86, 1, 0x86, 0x80, 0x90, 4,
                0x91, 0xb0, 0x20, 0, 22, 0x11, 8, 9, 0x1d, 0x40, 0, 0x86, 2, 0x90, 4, 0x91, 0xb0,
                0x20, 0, 26,
            ],
        ))
        .unwrap();
    let head: Vec<_> = "aaa bbbb cc".encode_utf16().collect();
    let child: Vec<_> = "cc dddd".encode_utf16().collect();
    write_member_unicode(&mut state, 5, 10, &head);
    write_member_unicode(&mut state, 8, 10, &child);
    state
        .input(InputAction::MoveTo { row: 4, column: 18 })
        .unwrap();
    let reflowed = state.input(InputAction::Character('c')).unwrap();
    assert_eq!(reflowed.outcome, InputOutcome::Accepted);
    assert_eq!(reflowed.applied.status.cursor, 7 * 80 + 10);
    state
        .input(InputAction::MoveTo { row: 7, column: 18 })
        .unwrap();
    assert_eq!(
        state.input(InputAction::Character('\0')).unwrap().outcome,
        InputOutcome::Accepted
    );
    let result = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&result.effects);
    let payload = parse_record(&packets[0]).unwrap().data;
    assert_eq!(&payload[3..9], &[0x11, 5, 10, 0x10, 0, 42]);
    let expected: Vec<_> = "aaa bbbb \0\0cccc dddd\0"
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect();
    assert_eq!(&payload[9..], expected);
}

#[test]
fn unicode_continued_dup_fills_each_members_return_units() {
    use ts5250_tn5250::datastream::input::{InputKey, InputOutcome};
    let mut state = continued_unicode_fixture(true, true, 8);
    write_member_unicode(&mut state, 5, 10, &[0x0041]);
    write_member_unicode(&mut state, 8, 10, &[0x3042, 0x3044]);
    state
        .apply_record(&record(
            2,
            &[4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x58, 0, 0x20, 0, 8],
        ))
        .unwrap();
    state
        .input(InputAction::MoveTo { row: 4, column: 9 })
        .unwrap();
    let result = state.input(InputAction::Key(InputKey::Dup)).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(result.applied.status.cursor, 5 * 80 + 9);
    let read = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&read.effects);
    let payload = parse_record(&packets[0]).unwrap().data;
    assert_eq!(&payload[3..9], &[0x11, 5, 10, 0x10, 0, 16]);
    assert_eq!(&payload[9..], &[0, b'*'].repeat(8));
}

#[test]
fn unicode_continued_overwrite_keeps_open_and_fixed_dbcs_modes() {
    unicode_continued_typing_keeps_dbcs_modes(false);
}

#[test]
fn unicode_continued_insert_keeps_open_and_fixed_dbcs_modes() {
    unicode_continued_typing_keeps_dbcs_modes(true);
}

fn unicode_continued_typing_keeps_dbcs_modes(insert: bool) {
    use ts5250_tn5250::datastream::input::{InputKey, InputOutcome};
    for mode in [0, 0x20, 0x40, 0x80] {
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        state
            .apply_record(&record(
                2,
                &[
                    4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x40, 0, 0x82, mode, 0x86, 1, 0x90, 4, 0x91,
                    0xb0, 0x20, 0, 12, 0x11, 8, 9, 0x1d, 0x40, 0, 0x86, 2, 0x90, 4, 0x91, 0xb0,
                    0x20, 0, 12,
                ],
            ))
            .unwrap();
        state
            .input(InputAction::MoveTo { row: 4, column: 9 })
            .unwrap();
        if insert {
            state
                .input(InputAction::Key(InputKey::ToggleInsert))
                .unwrap();
        }
        let result = state.input(InputAction::Character('一')).unwrap();
        assert_eq!(result.outcome, InputOutcome::Accepted, "mode {mode:02x}");
        assert!(
            result
                .applied
                .screen
                .text(&ScreenLimits::default())
                .unwrap()
                .contains('一'),
            "mode {mode:02x}"
        );
        let read = state.apply_record(&record(2, &[4, 0x83])).unwrap();
        let packets = replies(&read.effects);
        let payload = parse_record(&packets[0]).unwrap().data;
        assert_eq!(&payload[3..7], &[0x11, 5, 10, 0x10]);
        let (units, remainder) = payload[9..].as_chunks::<2>();
        assert!(remainder.is_empty());
        assert!(units.contains(&[0x4e, 0]), "mode {mode:02x}");
    }
}

#[test]
fn unicode_continued_local_end_preserves_auto_enter_and_field_exit() {
    use ts5250_tn5250::datastream::input::{InputOutcome, InputRejection};
    for flag in [0x80, 0x40] {
        let mut state = continued_unicode_fixture(true, true, 8);
        write_member_unicode(&mut state, 5, 10, &[0x0041, 0x0042, 0x0043]);
        write_member_unicode(&mut state, 8, 10, &[0x004a]);
        state
            .apply_record(&record(
                2,
                &[
                    4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x48, flag, 0x20, 0, 8, 4, 0x82, 0, 8,
                ],
            ))
            .unwrap();
        state
            .input(InputAction::MoveTo { row: 4, column: 12 })
            .unwrap();
        let result = state.input(InputAction::Character('D')).unwrap();
        assert_eq!(result.outcome, InputOutcome::Accepted);
        assert_eq!(result.applied.status.cursor, 4 * 80 + 12);
        if flag == 0x80 {
            assert!(result.applied.status.locked);
            let packets = replies(&result.applied.effects);
            assert_eq!(
                parse_record(&packets[0]).unwrap().data,
                &[
                    5, 13, 0xf1, 0x11, 5, 10, 0x10, 0, 10, 0, 0x41, 0, 0x42, 0, 0x43, 0, 0x44, 0,
                    0x4a
                ]
            );
        } else {
            assert!(result.applied.effects.is_empty());
            assert_eq!(
                state.input(InputAction::Character('E')).unwrap().outcome,
                InputOutcome::Rejected(InputRejection::Operator(24))
            );
        }
    }
}

fn three_unicode_members(middle: u8, last: u8) -> DisplayState {
    let mut state = state();
    let mut body = vec![4, 0x40, 4, 0x11, 0, 8];
    for (row, role) in [(5, 1), (6, 0), (middle, 3), (last, 2)] {
        body.extend([0x11, row, 9, 0x1d, if role == 1 { 0x48 } else { 0x40 }, 0]);
        if role == 0 {
            body.extend([0x20, 0, 2, 0xc4, 0xc5]);
        } else {
            body.extend([0x86, role, 0x90, 4, 0x91, 0xb0, 0x20, 0, 8]);
        }
    }
    state.apply_record(&record(2, &body)).unwrap();
    write_member_unicode(&mut state, 5, 10, &[0x0041, 0x0042]);
    write_member_unicode(&mut state, middle, 10, &[0x3042, 0x3044]);
    write_member_unicode(&mut state, last, 10, &[0x26c4, 0x005a]);
    state
}

fn continued_unicode_units(state: &mut DisplayState) -> Vec<u16> {
    let read = state.apply_record(&record(2, &[4, 0x83])).unwrap();
    let packets = replies(&read.effects);
    let data = parse_record(&packets[0]).unwrap().data;
    assert_eq!(&data[3..7], &[0x11, 5, 10, 0x10]);
    let (words, remainder) = data[9..].as_chunks::<2>();
    assert!(remainder.is_empty());
    assert_eq!(
        usize::from(u16::from_be_bytes([data[7], data[8]])),
        words.len() * 2
    );
    words.iter().copied().map(u16::from_be_bytes).collect()
}

#[test]
fn unicode_continuation_insert_moves_only_complete_existing_glyphs() {
    use ts5250_tn5250::datastream::input::{InputKey, InputOutcome};
    for (middle, last) in [(7, 9), (9, 7)] {
        let mut state = three_unicode_members(middle, last);
        state
            .input(InputAction::MoveTo { row: 4, column: 10 })
            .unwrap();
        state
            .input(InputAction::Key(InputKey::ToggleInsert))
            .unwrap();
        let inserted = state.input(InputAction::Character('Q')).unwrap();
        assert_eq!(inserted.outcome, InputOutcome::Accepted);
        assert_eq!(inserted.applied.status.cursor, 4 * 80 + 11);
        assert_eq!(
            continued_unicode_units(&mut state),
            [0x41, 0x51, 0x42, 0, 0, 0x3042, 0x3044, 0, 0, 0x26c4, 0x5a]
        );
    }
}

#[test]
fn unicode_continuation_delete_and_backspace_follow_effective_member_boundaries() {
    use ts5250_tn5250::datastream::input::{InputKey, InputOutcome};
    let mut state = three_unicode_members(7, 9);
    state
        .input(InputAction::MoveTo { row: 6, column: 9 })
        .unwrap();
    let result = state.input(InputAction::Key(InputKey::Delete)).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(result.applied.status.cursor, 6 * 80 + 9);
    assert_eq!(
        continued_unicode_units(&mut state),
        [0x41, 0x42, 0, 0, 0x3044, 0, 0, 0x26c4, 0x5a]
    );
    state
        .input(InputAction::MoveTo { row: 8, column: 9 })
        .unwrap();
    let result = state.input(InputAction::Key(InputKey::Backspace)).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(result.applied.status.cursor, 6 * 80 + 13);
    assert_eq!(
        continued_unicode_units(&mut state),
        [0x41, 0x42, 0, 0, 0x3044, 0, 0, 0x5a]
    );
}

#[test]
fn unicode_continuation_delete_removes_a_whole_surrogate_pair() {
    use ts5250_tn5250::datastream::input::{InputKey, InputOutcome};
    let mut state = three_unicode_members(7, 9);
    write_member_unicode(&mut state, 7, 10, &[0xd83d, 0xde00, 0x0044]);
    write_member_unicode(&mut state, 9, 10, &[0x0660, 0x0046]);
    state
        .input(InputAction::MoveTo { row: 6, column: 9 })
        .unwrap();
    let result = state.input(InputAction::Key(InputKey::Delete)).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(
        continued_unicode_units(&mut state),
        [0x41, 0x42, 0, 0, 0x44, 0, 0x0660, 0x46]
    );
}

#[test]
fn unicode_continuation_insert_at_capacity_leaves_all_members_intact() {
    use ts5250_tn5250::datastream::input::{InputKey, InputOutcome, InputRejection};
    let mut state = three_unicode_members(7, 9);
    write_member_unicode(&mut state, 5, 10, &[0x41, 0x42, 0x43, 0x44]);
    write_member_unicode(&mut state, 7, 10, &[0x45, 0x46, 0x47, 0x48]);
    write_member_unicode(&mut state, 9, 10, &[0x49, 0x4a, 0x4b, 0x4c]);
    state
        .input(InputAction::MoveTo { row: 4, column: 10 })
        .unwrap();
    state
        .input(InputAction::Key(InputKey::ToggleInsert))
        .unwrap();
    let result = state.input(InputAction::Character('Q')).unwrap();
    assert_eq!(
        result.outcome,
        InputOutcome::Rejected(InputRejection::Operator(18))
    );
    assert_eq!(result.applied.status.cursor, 4 * 80 + 10);
    assert_eq!(
        continued_unicode_units(&mut state),
        (0x41..=0x4c).collect::<Vec<_>>()
    );
}

#[test]
fn programmable_mouse_orders_accept_defined_length_and_frame_the_next_order() {
    let mut state = state();
    let applied = state
        .apply_record(&record(
            2,
            &[
                4, 0x11, 0, 8, 0x15, 0, 11, 0xd9, 0x55, 0xaa, 0xbb, 0xcc, 0x40, 1, 0, 0x31, 0x11,
                1, 2, 0xc3,
            ],
        ))
        .unwrap();
    assert!(applied.effects.is_empty());
    let screen = applied.screen.snapshot(&ScreenLimits::default()).unwrap();
    assert!(matches!(
        screen.cells()[1].content,
        PublicContent::Glyph { ch: 'C', .. }
    ));

    let cleared = state
        .apply_record(&record(
            2,
            &[4, 0x11, 0, 8, 0x15, 0, 7, 0xd9, 0x55, 0, 0, 0],
        ))
        .unwrap();
    assert!(cleared.effects.is_empty());
}

fn programmed_pointer(
    row: usize,
    column: usize,
    button: PointerButton,
    phase: PointerPhase,
    shifted: bool,
) -> InputAction {
    InputAction::Pointer {
        row,
        column,
        button,
        phase,
        shifted,
    }
}

fn with_programmed_mouse(entries: &[u8], read: u8) -> DisplayState {
    let mut state = state();
    let mut body = vec![4, 0x11, 0, 8, 0x15];
    body.extend(u16::try_from(7 + entries.len()).unwrap().to_be_bytes());
    body.extend([0xd9, 0x55, 0, 0, 0]);
    body.extend(entries);
    body.extend([4, read, 0, 8]);
    let installed = state.apply_record(&record(2, &body)).unwrap();
    assert!(installed.effects.is_empty());
    assert!(!installed.status.locked);
    state
}

#[test]
fn programmable_mouse_pair_keeps_first_position_and_one_read_body() {
    for (family, field) in [
        (0x52, &[0x11, 1, 3, 0xc1, 0x40, 0xc2][..]),
        (0x82, &[0x11, 1, 3, 0xc1, 0, 0xc2][..]),
        (0x42, &[0xc1, 0x40, 0xc2, 0x40][..]),
    ] {
        let mut state = with_programmed_mouse(&[0xd0, 1, 5, 0xf1], family);
        let first = state
            .input(programmed_pointer(
                4,
                9,
                PointerButton::Left,
                PointerPhase::Press,
                false,
            ))
            .unwrap();
        assert!(first.applied.effects.is_empty());
        let snapshot = first
            .applied
            .screen
            .snapshot(&ScreenLimits::default())
            .unwrap();
        let origin = 4 * 80 + 9;
        assert!(snapshot.grid()[origin].button_edge(GridDirection::Left));
        let unrelated = state
            .input(programmed_pointer(
                4,
                10,
                PointerButton::Middle,
                PointerPhase::Click,
                false,
            ))
            .unwrap();
        assert!(unrelated.applied.effects.is_empty());
        let done = state
            .input(programmed_pointer(
                5,
                11,
                PointerButton::Right,
                PointerPhase::Click,
                false,
            ))
            .unwrap();
        assert!(done.applied.status.locked);
        let packets = replies(&done.applied.effects);
        assert_eq!(packets.len(), 1);
        assert_eq!(
            parse_record(&packets[0]).unwrap().data,
            [&[6, 12, 0x80, 5, 10, 0xf1][..], field].concat()
        );
        assert!(
            done.applied
                .screen
                .snapshot(&ScreenLimits::default())
                .unwrap()
                .grid()
                .is_empty()
        );
    }
}

#[test]
fn programmable_mouse_single_retains_origin_cursor_and_can_send_zero_aid() {
    let mut state = with_programmed_mouse(&[0, 17, 0, 0], 0x82);
    let cursor = state.input_status().cursor;
    let undefined = state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Middle,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    assert!(undefined.applied.effects.is_empty());
    let done = state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Middle,
            PointerPhase::Click,
            true,
        ))
        .unwrap();
    assert_eq!(done.applied.status.cursor, cursor);
    let packets = replies(&done.applied.effects);
    assert_eq!(
        parse_record(&packets[0]).unwrap().data,
        &[1, 3, 0, 0x11, 1, 3, 0xc1, 0, 0xc2]
    );
}

#[test]
fn programmable_mouse_marker_preserves_the_host_grid_and_stays_inside_the_frame() {
    for (row, column) in [(4, 9), (4, 79), (23, 79)] {
        let mut state = with_programmed_mouse(&[0x90, 1, 5, 0], 0x52);
        state
            .apply_record(&record(
                2,
                &[
                    4,
                    0x11,
                    0,
                    0,
                    0x15,
                    0,
                    18,
                    0xd9,
                    0x60,
                    1,
                    0x20,
                    0,
                    0x20,
                    0,
                    4,
                    8,
                    7,
                    4,
                    0,
                    (row + 1) as u8,
                    (column + 1) as u8,
                    1,
                    1,
                ],
            ))
            .unwrap();
        let limits = ScreenLimits::default();
        let origin = row * 80 + column;
        let prior = state.screen(&limits).unwrap().snapshot(&limits).unwrap();
        let stroke = prior.grid()[origin].stroke(GridDirection::Top);
        assert!(stroke.is_some());
        let first = state
            .input(programmed_pointer(
                row,
                column,
                PointerButton::Left,
                PointerPhase::Press,
                false,
            ))
            .unwrap();
        let marked = first.applied.screen.snapshot(&limits).unwrap();
        assert_eq!(marked.grid()[origin].stroke(GridDirection::Top), stroke);
        assert!(marked.grid()[origin].button_edge(GridDirection::Left));
        let right = if column == 79 { origin } else { origin + 1 };
        assert!(marked.grid()[right].button_edge(GridDirection::Right));
        if column == 79 && origin + 1 < marked.grid().len() {
            assert!(!marked.grid()[origin + 1].button_edge(GridDirection::Right));
        }
        let done = state
            .input(programmed_pointer(
                5,
                11,
                PointerButton::Right,
                PointerPhase::Click,
                false,
            ))
            .unwrap();
        let restored = done.applied.screen.snapshot(&limits).unwrap();
        assert_eq!(restored.grid(), prior.grid());
        let packets = replies(&done.applied.effects);
        assert_eq!(
            &parse_record(&packets[0]).unwrap().data[..6],
            &[1, 3, 0x80, (row + 1) as u8, (column + 1) as u8, 0]
        );
    }
}

#[test]
fn programmable_mouse_preserves_prefix_only_and_deferred_first_position() {
    let pointer = |row, col, button, phase| programmed_pointer(row, col, button, phase, false);
    let first = pointer(4, 9, PointerButton::Left, PointerPhase::Press);
    let second = pointer(5, 11, PointerButton::Right, PointerPhase::Click);
    for (code, read) in [(0xbd, 0x52), (0xf1, 0x11)] {
        let mut state = with_programmed_mouse(&[0xc0, 1, 5, code], read);
        state.input(first).unwrap();
        let done = state.input(second).unwrap();
        let applied = if read == 0x11 {
            assert!(done.applied.effects.is_empty());
            assert!(done.queued_aid.is_some());
            state.apply_record(&record(2, &[4, 0x52, 0, 8])).unwrap()
        } else {
            done.applied
        };
        let packets = replies(&applied.effects);
        assert_eq!(packets.len(), 1);
        let data = parse_record(&packets[0]).unwrap().data;
        assert_eq!(&data[2..6], &[0x80, 5, 10, code]);
        if read == 0x11 {
            assert_eq!(&data[6..], &[0x11, 1, 3, 0xc1, 0x40, 0xc2]);
        } else {
            assert_eq!(data, [6, 12, 0x80, 5, 10, code]);
        }
    }
}

fn mouse_gui_field(state: &mut DisplayState, kind: u8, row: u8, column: u8, data: &[u8]) {
    let mut body = vec![4, 0x11, 0, 8, 0x11, row, column, 0x15];
    body.extend(u16::try_from(4 + data.len()).unwrap().to_be_bytes());
    body.extend([0xd9, kind]);
    body.extend(data);
    let applied = state.apply_record(&record(2, &body)).unwrap();
    assert!(applied.effects.is_empty());
}

const MOUSE_CHOICE: [u8; 24] = [
    0, 0, 0, 0x11, 0, 0, 0, 0, 0, 5, 1, 1, 0, 0, 0, 0, 8, 0x10, 0, 0, 0x80, 0xc1, 0xc2, 0xc3,
];

#[test]
fn programmable_mouse_prioritizes_gui_controls_only_on_plain_left_input() {
    let mut state = with_programmed_mouse(
        &[0x40, 1, 0, 0x31, 0x40, 2, 0, 0x31, 0x40, 11, 0, 0x31],
        0x52,
    );
    mouse_gui_field(&mut state, 0x50, 5, 10, &MOUSE_CHOICE);
    let press = state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Left,
            PointerPhase::Press,
            false,
        ))
        .unwrap();
    assert!(press.applied.effects.is_empty());
    let pressed = state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Left,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    assert!(pressed.applied.effects.is_empty());
    assert!(pressed.applied.screen.selections()[0].choices[0].selected);
    let shifted = state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Left,
            PointerPhase::Click,
            true,
        ))
        .unwrap();
    assert_eq!(
        parse_record(&replies(&shifted.applied.effects)[0])
            .unwrap()
            .data[2],
        0x31
    );

    let mut state = with_programmed_mouse(&[0x40, 2, 0, 0x31], 0x52);
    mouse_gui_field(
        &mut state,
        0x53,
        5,
        10,
        &[0x80, 0, 0, 0, 1, 0x2c, 0, 0, 0, 0x64, 8],
    );
    let clicked = state
        .input(programmed_pointer(
            4,
            10,
            PointerButton::Left,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    assert_eq!(
        parse_record(&replies(&clicked.applied.effects)[0])
            .unwrap()
            .data[2],
        0xd9
    );
}

#[test]
fn programmable_mouse_pointer_field_precedence_depends_on_gui_context() {
    for (gui, control, shifted, expected) in [
        (true, 0x32, false, 0x32),
        (false, 0x32, false, 0x31),
        (true, 0, false, 0x31),
        (true, 0x32, true, 0x31),
    ] {
        let mut state = with_programmed_mouse(&[0x40, 2, 0, 0x31, 0x40, 11, 0, 0x31], 0x52);
        if gui {
            mouse_gui_field(&mut state, 0x50, 3, 40, &MOUSE_CHOICE);
        }
        let setup = state
            .apply_record(&record(
                2,
                &[
                    4, 0x11, 0, 8, 0x11, 5, 9, 0x1d, 0x40, 0, 0x8a, control, 0x20, 0, 5, 0xc4,
                    0xc5, 4, 0x52, 0, 8,
                ],
            ))
            .unwrap();
        assert!(!setup.status.locked);
        let clicked = state
            .input(programmed_pointer(
                4,
                9,
                PointerButton::Left,
                PointerPhase::Click,
                shifted,
            ))
            .unwrap();
        let packets = replies(&clicked.applied.effects);
        assert_eq!(
            &parse_record(&packets[0]).unwrap().data[..3],
            &[5, 10, expected]
        );
    }
}

#[test]
fn programmable_mouse_click_acknowledges_errors_only_on_the_message_line() {
    use ts5250_tn5250::datastream::input::{InputBlock, InputOutcome};
    let mut state = with_programmed_mouse(&[0x40, 5, 0, 0x31, 0x40, 11, 0, 0x31], 0x52);
    state.apply_record(&record(2, &[4, 0x21, 0xf0])).unwrap();
    for (row, button) in [(23, PointerButton::Right), (22, PointerButton::Left)] {
        let ignored = state
            .input(programmed_pointer(
                row,
                3,
                button,
                PointerPhase::Click,
                true,
            ))
            .unwrap();
        assert_eq!(
            ignored.outcome,
            InputOutcome::Ignored(InputBlock::HostError)
        );
        assert!(ignored.applied.effects.is_empty());
    }
    let acknowledged = state
        .input(programmed_pointer(
            23,
            3,
            PointerButton::Left,
            PointerPhase::Click,
            true,
        ))
        .unwrap();
    assert_eq!(acknowledged.outcome, InputOutcome::Accepted);
    assert!(matches!(
        &*acknowledged.applied.effects,
        [Effect::ErrorMessage(false)]
    ));
}

#[test]
fn programmable_mouse_uses_pull_down_cancel_and_selection_auto_aids() {
    let mut state = with_programmed_mouse(&[], 0x52);
    let mut pull_down = MOUSE_CHOICE;
    pull_down[3] = 0x31;
    pull_down[15] = 0x32;
    mouse_gui_field(&mut state, 0x50, 5, 10, &pull_down);
    state
        .input(InputAction::MoveTo { row: 4, column: 10 })
        .unwrap();
    let cancelled = state
        .input(programmed_pointer(
            7,
            9,
            PointerButton::Left,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    let packets = replies(&cancelled.applied.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[..3],
        &[8, 10, 0x32]
    );

    let mut state = with_programmed_mouse(&[], 0x52);
    let mut auto = MOUSE_CHOICE[..16].to_vec();
    auto[0] = 4;
    auto[1] = 2;
    auto.extend([9, 0x10, 4, 0, 0x80, 0x32, 0xc1, 0xc2, 0xc3]);
    mouse_gui_field(&mut state, 0x50, 5, 10, &auto);
    let previous = state.input_status().cursor;
    let selected = state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Left,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    let packets = replies(&selected.applied.effects);
    let body = parse_record(&packets[0]).unwrap().data;
    assert_eq!(&body[..3], &[5, 10, 0x32]);
    assert!(body.ends_with(&[0x11, 5, 11, 0, 0x20]));
    assert_eq!(selected.applied.status.cursor, previous);
    assert!(!selected.applied.screen.selections()[0].choices[0].selected);
}

#[test]
fn programmable_mouse_click_respects_field_departure_and_uses_absolute_window_movement() {
    use ts5250_tn5250::datastream::input::{InputOutcome, InputRejection};
    let mut state = with_programmed_mouse(&[0x40, 2, 0, 0x31], 0x52);
    state
        .apply_record(&record(
            2,
            &[
                4, 0x11, 0, 8, 0x11, 1, 2, 0x1d, 0x48, 7, 0x20, 0, 4, 0xc1, 0, 0xc2, 0, 4, 0x52, 0,
                8,
            ],
        ))
        .unwrap();
    state
        .input(InputAction::MoveTo { row: 0, column: 2 })
        .unwrap();
    let blocked = state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Left,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    assert_eq!(
        blocked.outcome,
        InputOutcome::Rejected(InputRejection::Operator(20))
    );
    assert_eq!(blocked.applied.status.cursor, 2);
    assert!(!blocked.applied.status.locked);

    let mut state = with_programmed_mouse(&[], 0x52);
    mouse_gui_field(
        &mut state,
        0x51,
        2,
        32,
        &[0x80, 0, 0, 11, 8, 8, 16, 0x80, 0, 0, 0, 0xe6, 0xc9],
    );
    state
        .input(InputAction::MoveTo { row: 2, column: 35 })
        .unwrap();
    let moved = state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Left,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    assert_eq!(moved.outcome, InputOutcome::Accepted);
    assert_eq!(moved.applied.status.cursor, 4 * 80 + 9);
    assert!(moved.applied.effects.is_empty());
}

#[test]
fn programmable_mouse_sends_only_the_first_locked_single_after_unlock() {
    use ts5250_tn5250::datastream::input::{InputBlock, InputOutcome};
    let mut state =
        with_programmed_mouse(&[0x60, 1, 0, 0x31, 0x60, 5, 0, 0x32, 0x60, 7, 0, 0], 0x52);
    let locked = state.apply_record(&record(2, &[4, 0x11, 0x20, 0])).unwrap();
    assert!(locked.status.locked);
    let zero = state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Middle,
            PointerPhase::Press,
            false,
        ))
        .unwrap();
    assert_eq!(zero.outcome, InputOutcome::Ignored(InputBlock::Locked));
    let first = state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Left,
            PointerPhase::Press,
            false,
        ))
        .unwrap();
    assert_eq!(first.outcome, InputOutcome::Accepted);
    assert!(first.applied.effects.is_empty());
    let second = state
        .input(programmed_pointer(
            5,
            11,
            PointerButton::Right,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    assert_eq!(second.outcome, InputOutcome::Ignored(InputBlock::Locked));
    assert!(second.applied.effects.is_empty());

    let unlocked = state.apply_record(&record(2, &[4, 0x11, 0, 8])).unwrap();
    let packets = replies(&unlocked.effects);
    assert_eq!(packets.len(), 1);
    assert_eq!(&parse_record(&packets[0]).unwrap().data[..3], &[1, 3, 0x31]);
    assert!(unlocked.status.locked);
    assert!(unlocked.aid.input_record.is_none());
    assert_eq!(unlocked.aid.queued_record.unwrap().effect, 0);
    assert!(
        state
            .apply_record(&record(2, &[4, 0x11, 0, 8]))
            .unwrap()
            .effects
            .is_empty()
    );
}

#[test]
fn programmable_mouse_does_not_queue_a_single_while_the_pair_is_pending() {
    use ts5250_tn5250::datastream::input::{InputBlock, InputOutcome};
    let mut state = with_programmed_mouse(&[0xd0, 1, 5, 0x31, 0x60, 8, 0, 0x32], 0x52);
    state
        .input(programmed_pointer(
            4,
            9,
            PointerButton::Left,
            PointerPhase::Press,
            false,
        ))
        .unwrap();
    state.apply_record(&record(2, &[4, 0x11, 0x20, 0])).unwrap();
    let single = state
        .input(programmed_pointer(
            5,
            10,
            PointerButton::Middle,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    assert_eq!(single.outcome, InputOutcome::Ignored(InputBlock::Locked));
    let unlocked = state.apply_record(&record(2, &[4, 0x11, 0, 8])).unwrap();
    assert!(unlocked.effects.is_empty());
    let done = state
        .input(programmed_pointer(
            5,
            11,
            PointerButton::Right,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    let packets = replies(&done.applied.effects);
    assert_eq!(
        &parse_record(&packets[0]).unwrap().data[..6],
        &[6, 12, 0x80, 5, 10, 0x31]
    );
}

#[test]
fn programmable_mouse_unlocked_aid_can_wait_for_the_next_host_read() {
    use ts5250_tn5250::datastream::input::InputOutcome;
    let mut state = with_programmed_mouse(&[0x20, 5, 0, 0x32], 0x11);
    state.apply_record(&record(2, &[4, 0x11, 0x20, 0])).unwrap();
    let queued = state
        .input(programmed_pointer(
            5,
            11,
            PointerButton::Right,
            PointerPhase::Click,
            false,
        ))
        .unwrap();
    assert_eq!(queued.outcome, InputOutcome::Accepted);
    let unlocked = state.apply_record(&record(2, &[4, 0x11, 0, 8])).unwrap();
    assert!(unlocked.effects.is_empty());
    assert!(unlocked.status.locked);
    let read = state.apply_record(&record(2, &[4, 0x52, 0, 8])).unwrap();
    let packets = replies(&read.effects);
    assert_eq!(packets.len(), 1);
    assert_eq!(&parse_record(&packets[0]).unwrap().data[..3], &[1, 3, 0x32]);
    assert!(read.aid.input_record.is_none());
    assert_eq!(read.aid.queued_record.unwrap().effect, 0);
    assert!(
        state
            .apply_record(&record(2, &[4, 0x11, 0, 8]))
            .unwrap()
            .effects
            .is_empty()
    );
}

#[test]
fn programmable_mouse_preserves_the_aid_already_waiting_for_a_read() {
    use ts5250_tn5250::datastream::input::InputOutcome;
    for unlock_first in [false, true] {
        let mut state = with_programmed_mouse(&[0x20, 5, 0, 0x32], 0x11);
        let enter = state.input(InputAction::Aid(AidKey::Enter)).unwrap();
        let earlier = enter.queued_aid.unwrap();
        assert!(enter.applied.status.locked);
        let pointer = state
            .input(programmed_pointer(
                5,
                11,
                PointerButton::Right,
                PointerPhase::Click,
                false,
            ))
            .unwrap();
        assert_eq!(pointer.outcome, InputOutcome::Accepted);
        assert!(pointer.queued_aid.is_none());

        if unlock_first {
            let unlock = state.apply_record(&record(2, &[4, 0x11, 0, 8])).unwrap();
            assert!(unlock.effects.is_empty());
            assert!(unlock.status.locked);
            assert_eq!(unlock.aid.pending, Some(earlier));
        }
        let read = record(2, &[4, 0x52, 0, 8]);
        let first = state.apply_record(&read).unwrap();
        let packets = replies(&first.effects);
        assert_eq!(packets.len(), 1);
        assert_eq!(parse_record(&packets[0]).unwrap().data[2], 0xf1);
        assert_eq!(first.aid.queued_record.unwrap().id, earlier);
        let later = first.aid.pending.unwrap();
        assert_ne!(earlier, later);

        let next = state.apply_record(&read).unwrap();
        let packets = replies(&next.effects);
        assert_eq!(packets.len(), 1);
        assert_eq!(parse_record(&packets[0]).unwrap().data[2], 0x32);
        assert_eq!(next.aid.queued_record.unwrap().id, later);
        assert!(next.aid.pending.is_none());
    }
}
