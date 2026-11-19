//! Real immediate field consumers return logical GDS at their command point; no network or source process is involved.
use ts5250_tn5250::{
    datastream::{
        DisplayConfig, DisplayState, effects::Effect, error::DisplayError, limits::DisplayLimits,
    },
    protocol::gds::{RecordOptions, build_record, parse_record},
    screen::{limits::ScreenLimits, model::PublicContent},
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
/// Unsupported metadata after an earlier reply causes the entire uncommitted result/latch/state to roll back.
#[test]
fn later_unsupported_fcw_discards_uncommitted_reply_and_latch() {
    for (fcw, operand) in [(0x80, 0), (0x84, 0), (0x86, 0x80)] {
        let mut s = state();
        let before = s
            .screen(&ScreenLimits::default())
            .unwrap()
            .text(&ScreenLimits::default())
            .unwrap();
        let result = s.apply_record(&record(
            2,
            &[4, 0x72, 4, 17, 0, 0, 29, 64, 0, fcw, operand, 32, 0, 4],
        ));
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
