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
