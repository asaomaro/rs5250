//! Native saved payloads exercise the public pure boundary; neither vendor object formats nor Node are test dependencies.
use ts5250_tn5250::{
    datastream::{
        DisplayConfig, DisplayState,
        apply::Progress,
        effects::{Effect, QueryKind},
        error::{DisplayError, DisplayResource},
        limits::DisplayLimits,
    },
    protocol::gds::{RecordOptions, build_record, parse_record},
    screen::limits::ScreenLimits,
    terminal_type::ScreenSize,
};
/// An explicit encoding and native default bounds make every test independent of process configuration.
fn state(limits: DisplayLimits) -> DisplayState {
    DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size27x132,
        },
        limits,
    )
    .unwrap()
}
/// Wrap the complete owned command stream using the production wire owner.
fn record(opcode: u8, body: &[u8]) -> Vec<u8> {
    build_record(opcode, body, RecordOptions::default()).unwrap()
}
/// Extract caller-owned save bytes without making raw state publicly accessible.
fn reply(effects: &[Effect]) -> Vec<u8> {
    let values: Vec<_> = effects
        .iter()
        .filter_map(|e| {
            if let Effect::SendRecord(b) = e {
                let data = parse_record(b.as_slice()).unwrap().data;
                if data.starts_with(&[4, 18]) || data.starts_with(&[4, 19]) {
                    Some(b.as_slice())
                } else {
                    None
                }
            } else {
                None
            }
        })
        .collect();
    assert_eq!(values.len(), 1);
    values[0].to_vec()
}
/// Public text is already masked and uses native scalar semantics.
fn text(s: &DisplayState) -> String {
    s.screen(&ScreenLimits::default())
        .unwrap()
        .text(&ScreenLimits::default())
        .unwrap()
}
/// Native v1 binds CCSID and the destination geometry limit, rather than an unencoded producer configuration identity.
#[test]
fn normal_snapshots_share_geometry_while_unsupported_alternate_frames_are_rejected() {
    let limits = DisplayLimits::default();
    for (source_alternate, target_alternate) in [
        (ScreenSize::Size27x132, ScreenSize::Size24x80),
        (ScreenSize::Size24x80, ScreenSize::Size27x132),
    ] {
        let config = |alternate| DisplayConfig {
            ccsid: 939,
            alternate,
        };
        let mut source = DisplayState::new(config(source_alternate), limits).unwrap();
        let mut target = DisplayState::new(config(target_alternate), limits).unwrap();
        source
            .apply_record(&record(2, &[4, 17, 0, 0, 0xc1]))
            .unwrap();
        let saved = source.apply_record(&record(2, &[4, 2])).unwrap();
        let bytes = reply(&saved.effects);
        let parsed = parse_record(&bytes).unwrap();
        target.apply_record(&record(5, parsed.data)).unwrap();
        assert_eq!(text(&target), text(&source));
    }

    let mut source = state(limits);
    source.apply_record(&record(2, &[4, 0x20, 0])).unwrap();
    let saved = source.apply_record(&record(2, &[4, 2])).unwrap();
    let bytes = reply(&saved.effects);
    let parsed = parse_record(&bytes).unwrap();
    let mut target = DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size24x80,
        },
        limits,
    )
    .unwrap();
    assert!(matches!(
        target.apply_record(&record(5, parsed.data)),
        Err(DisplayError::InvalidSavedPayload)
    ));
}
/// Full responses bind the current GDS opcode/CLIENT flag and restore only their native declared payload, retaining a trailing READ.
#[test]
fn full_save_restores_text_and_preserves_trailing_command() {
    let mut s = state(DisplayLimits::default());
    s.apply_record(&record(2, &[4, 17, 0, 0, 0xc1, 0xc2]))
        .unwrap();
    let before = text(&s);
    let saved = s.apply_record(&record(4, &[4, 2, 4, 0x42, 0, 0])).unwrap();
    let bytes = reply(&saved.effects);
    let parsed = parse_record(&bytes).unwrap();
    assert_eq!((parsed.opcode, parsed.flag2), (4, 128));
    assert_eq!(&parsed.data[..2], &[4, 18]);
    assert_eq!(&parsed.data[2..6], b"N5SF");
    s.apply_record(&record(2, &[4, 17, 0, 0, 0xc3])).unwrap();
    let mut restore = parsed.data.to_vec();
    restore.extend_from_slice(&[4, 0x62]);
    let applied = s.apply_record(&record(5, &restore)).unwrap();
    assert_eq!(text(&s), before);
    assert!(
        applied
            .effects
            .iter()
            .any(|e| matches!(e, Effect::SendRecord(bytes) if parse_record(bytes.as_slice()).unwrap().data.len()==1920))
    );
}
/// A partial body has a real zero-length restore prefix; repeated saves retain only the last snapshot.
#[test]
fn partial_last_slot_and_flat_row_crossing_are_real_restore_operations() {
    let mut s = state(DisplayLimits::default());
    let body = [
        4, 17, 0, 0, 17, 1, 73, 0xc1, 0xc2, 0xc3, 4, 3, 1, 73, 0, 2, 7, 4, 17, 0, 0, 17, 1, 73,
        0xc4, 4, 3, 1, 73, 0, 2, 7,
    ];
    let result = s.apply_record(&record(2, &body)).unwrap();
    let bytes = reply(&result.effects);
    let parsed = parse_record(&bytes).unwrap();
    assert_eq!(&parsed.data[..6], &[4, 19, 0, 0, 4, 19]);
    assert_eq!(
        usize::from(u16::from_be_bytes([parsed.data[6], parsed.data[7]])),
        parsed.data.len() - 8
    );
    s.apply_record(&record(2, &[4, 17, 0, 0, 17, 1, 73, 0xc5]))
        .unwrap();
    s.apply_record(&record(5, parsed.data)).unwrap();
    assert_eq!(text(&s).chars().nth(72), Some('D'));
}
/// Deferred partial ownership survives two message waits without re-emitting a snapshot or repeating a header prelude.
#[test]
fn partial_save_is_retained_until_continuation_completion() {
    let mut s = state(DisplayLimits::default());
    let mut body = vec![
        4, 3, 1, 1, 0, 1, 1, 4, 0x21, 0xc1, 4, 17, 0, 0, 0xc2, 4, 0x21, 0xc3, 4, 17, 0, 0, 0xc4,
    ];
    let first = s.apply_record(&record(2, &body)).unwrap();
    assert_eq!(first.progress, Progress::AwaitingMessageAck);
    assert!(
        !first
            .effects
            .iter()
            .any(|e| matches!(e, Effect::SendRecord(_)))
    );
    let second = s.acknowledge_message().unwrap();
    assert_eq!(second.progress, Progress::AwaitingMessageAck);
    assert!(
        !second
            .effects
            .iter()
            .any(|e| matches!(e, Effect::SendRecord(_)))
    );
    let final_result = s.acknowledge_message().unwrap();
    assert_eq!(final_result.progress, Progress::Complete);
    reply(&final_result.effects);
    body.clear();
}
/// Schema corruption and exact SavedBytes failure preserve the complete prior public state.
#[test]
fn malformed_native_payload_and_saved_bound_leave_state_unchanged() {
    let mut s = state(DisplayLimits::default());
    s.apply_record(&record(2, &[4, 17, 0, 0, 0xc1])).unwrap();
    let bytes = reply(&s.apply_record(&record(2, &[4, 2])).unwrap().effects);
    let mut body = parse_record(&bytes).unwrap().data.to_vec();
    body[6] = 1;
    let before = text(&s);
    assert_eq!(
        s.apply_record(&record(5, &body)).unwrap_err(),
        DisplayError::InvalidSavedPayload
    );
    assert_eq!(text(&s), before);
    let mut bounded = state(DisplayLimits {
        max_saved_bytes: 48 + 15 - 1,
        ..DisplayLimits::default()
    });
    assert!(matches!(
        bounded.apply_record(&record(2, &[4, 2])),
        Err(DisplayError::Limit {
            resource: DisplayResource::SavedBytes,
            ..
        })
    ));
    assert!(text(&bounded).chars().all(|c| c == ' '));
}
/// Query intentions carry only a verified identity; no fabricated capability bytes are sent.
#[test]
fn query_variants_and_defined_no_reply_controls_are_distinct() {
    let cases = [
        (
            vec![0, 5, 0xd9, 0x70, 0],
            Some(QueryKind::DeviceCapabilities),
        ),
        (vec![0, 5, 0xd9, 0x70, 1], None),
        (vec![0, 4, 0xd9, 0x71], None),
        (vec![0, 6, 0xd9, 0x72, 0x40, 0], Some(QueryKind::Unicode)),
        (
            vec![0, 6, 0xd9, 0x72, 0x40, 1],
            Some(QueryKind::CharsetSummary),
        ),
        (vec![0, 5, 0xd9, 0x72, 0], None),
        (vec![0, 7, 0xd9, 0x72, 0, 0, 0], None),
    ];
    for (query, expected) in cases {
        let mut s = state(DisplayLimits::default());
        let mut body = vec![4, 0x42, 0, 0, 4, 0xf3];
        body.extend(query);
        let a = s.apply_record(&record(2, &body)).unwrap();
        let actual: Vec<_> = a
            .effects
            .iter()
            .filter_map(|e| {
                if let Effect::QueryRequest(q) = e {
                    Some(*q)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(actual, expected.into_iter().collect::<Vec<_>>());
        assert!(!a.effects.iter().any(|e| matches!(e, Effect::SendRecord(_))));
    }
    // Truncated D9/70 query still fails; unknown complete WSF classes/subtypes are ignored cleanly.
    {
        let mut s = state(DisplayLimits::default());
        let before = text(&s);
        let body = vec![4, 0xf3, 0, 4, 0xd9, 0x70];
        assert!(s.apply_record(&record(2, &body)).is_err());
        assert_eq!(text(&s), before);
    }
    for query in [vec![0, 4, 0xd9, 0x73], vec![0, 4, 0xda, 0x71]] {
        let mut s = state(DisplayLimits::default());
        let mut body = vec![4, 0xf3];
        body.extend(query);
        let a = s.apply_record(&record(2, &body)).unwrap();
        assert!(!a.effects.iter().any(|e| matches!(e, Effect::QueryRequest(_))));
    }
}

/// Four-column wire units and declaration-based hidden spans survive self-save without a lossy text adapter.
#[test]
fn unicode_four_spans_and_hidden_fields_survive_native_self_restore() {
    use ts5250_tn5250::screen::model::{Columns, PublicContent};
    let limits = DisplayLimits::default();
    let mut s = state(limits);
    let body = [
        4, 17, 0, 0, 21, 0, 12, 0xd9, 0x54, 0x40, 0, 0x34, 0xb0, 0xd8, 0x40, 0xdc, 0x0b,
    ];
    let first = s.apply_record(&record(2, &body)).unwrap();
    let before = first.screen.text(&limits.screen).unwrap();
    let snapshot = first.screen.snapshot(&limits.screen).unwrap();
    assert!(matches!(
        snapshot.cells()[0].content,
        PublicContent::Glyph {
            ch: '𠀋',
            columns: Columns::Four
        }
    ));
    let bytes = reply(&s.apply_record(&record(2, &[4, 2])).unwrap().effects);
    s.apply_record(&record(2, &[4, 0x40])).unwrap();
    let restored = s
        .apply_record(&record(5, parse_record(&bytes).unwrap().data))
        .unwrap();
    assert_eq!(restored.screen.text(&limits.screen).unwrap(), before);
    assert!(matches!(
        restored.screen.snapshot(&limits.screen).unwrap().cells()[0].content,
        PublicContent::Glyph {
            ch: '𠀋',
            columns: Columns::Four
        }
    ));
    s.apply_record(&record(2, &[4, 17, 0, 0, 29, 64, 0, 39, 0, 4, 0xc1, 0xc2]))
        .unwrap();
    let hidden = text(&s);
    assert!(!hidden.contains('A'));
    let bytes = reply(&s.apply_record(&record(2, &[4, 2])).unwrap().effects);
    s.apply_record(&record(2, &[4, 0x40])).unwrap();
    s.apply_record(&record(5, parse_record(&bytes).unwrap().data))
        .unwrap();
    assert_eq!(text(&s), hidden);
    let debug = format!("{s:?}");
    assert!(!debug.contains("N5SF"));
}

/// Deferred saved bytes and effect counts remain owned across an atomic failed acknowledgement.
#[test]
fn continuation_effect_limits_are_cumulative_and_failure_keeps_snapshot_and_message() {
    let body = [4, 3, 1, 1, 0, 1, 1, 4, 0x21, 0xc1, 4, 17, 0, 0, 0xc2];
    for (max_effects, ok) in [(2, false), (3, true)] {
        let mut s = state(DisplayLimits {
            max_effects,
            ..DisplayLimits::default()
        });
        let first = s.apply_record(&record(2, &body)).unwrap();
        assert_eq!(first.progress, Progress::AwaitingMessageAck);
        let before = text(&s);
        let result = s.acknowledge_message();
        assert_eq!(result.is_ok(), ok);
        if ok {
            reply(&result.unwrap().effects);
        } else {
            let error = result.unwrap_err();
            assert!(matches!(error, DisplayError::ContinuationFailed { .. }));
            assert_eq!(text(&s), before);
            assert_eq!(s.acknowledge_message().unwrap_err(), error);
            assert_eq!(
                s.apply_record(&record(0, &[])).unwrap_err(),
                DisplayError::Busy
            );
        }
    }
}

/// Opcode4's direct full-save prefix differs from its generic short/full, partial, and empty bodies.
#[test]
fn gds_save_direct_prefix_and_generic_partial_have_distinct_tail_semantics() {
    let mut s = state(DisplayLimits::default());
    for (body, read) in [
        (vec![4, 2, 4, 0x62], false),
        (vec![4, 3, 1, 1, 0, 1, 1, 4, 0x62], true),
    ] {
        let a = s.apply_record(&record(4, &body)).unwrap();
        reply(&a.effects);
        assert_eq!(
            a.effects
                .iter()
                .any(|e| matches!(e, Effect::SendRecord(bytes) if parse_record(bytes.as_slice()).unwrap().data.len()==1920)),
            read
        );
    }
    let short = s.apply_record(&record(4, &[4, 2])).unwrap();
    reply(&short.effects);
    assert!(s.apply_record(&record(4, &[])).unwrap().effects.is_empty());
}

/// CU shrinking clears only the selected active plane; self-restore resizes while keeping visited flat content outside the saved region.
#[test]
fn partial_geometry_restore_retains_current_flat_prefix_and_inactive_tail() {
    let limits = DisplayLimits::default();
    let mut s = state(limits);
    let save24 = reply(
        &s.apply_record(&record(2, &[4, 3, 1, 1, 0, 1, 1]))
            .unwrap()
            .effects,
    );
    s.apply_record(&record(
        2,
        &[
            4, 0x20, 0, 4, 17, 0, 0, 17, 4, 105, 0xc2, 17, 14, 85, 0xc3, 17, 16, 21, 0xc1,
        ],
    ))
    .unwrap();
    let save27 = reply(
        &s.apply_record(&record(2, &[4, 3, 1, 1, 0, 1, 1]))
            .unwrap()
            .effects,
    );
    s.apply_record(&record(5, parse_record(&save24).unwrap().data))
        .unwrap();
    assert_eq!(s.screen(&limits.screen).unwrap().geometry().len(), 1920);
    let t = text(&s);
    assert_eq!(t.chars().nth(500), Some('B'));
    assert_eq!(t.chars().nth(1800), Some('C'));
    s.apply_record(&record(
        2,
        &[4, 0x40, 4, 17, 0, 0, 17, 7, 21, 0xc2, 17, 23, 41, 0xc3],
    ))
    .unwrap();
    s.apply_record(&record(5, parse_record(&save27).unwrap().data))
        .unwrap();
    let t = text(&s);
    assert_eq!(s.screen(&limits.screen).unwrap().geometry().len(), 3564);
    assert_eq!(t.chars().nth(500), Some('B'));
    assert_eq!(t.chars().nth(1800), Some('C'));
    assert_eq!(t.chars().nth(2000), Some('A'));
    let mut other = DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size24x80,
        },
        limits,
    )
    .unwrap();
    assert_eq!(
        other
            .apply_record(&record(5, parse_record(&save27).unwrap().data))
            .unwrap_err(),
        DisplayError::InvalidSavedPayload
    );
}

/// Saving inside a record resolves only the saved snapshot; a later write still completes the live record's actual pending interval.
#[test]
fn same_record_sbcs_shift_snapshot_is_independent_of_later_write() {
    let limits = DisplayLimits::default();
    let config = DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size24x80,
    };
    let first = [4, 17, 0, 0, 14, 65, 66, 15];
    let mut baseline = DisplayState::new(config, limits).unwrap();
    baseline.apply_record(&record(2, &first)).unwrap();
    let expected = text(&baseline);
    let mut s = DisplayState::new(config, limits).unwrap();
    let mut body = first.to_vec();
    body.extend_from_slice(&[4, 2, 4, 17, 0, 0, 17, 2, 1, 0xc1]);
    let a = s.apply_record(&record(2, &body)).unwrap();
    let saved = reply(&a.effects);
    assert!(matches!(
        s.screen(&limits.screen)
            .unwrap()
            .snapshot(&limits.screen)
            .unwrap()
            .cells()[80]
            .content,
        ts5250_tn5250::screen::model::PublicContent::Glyph { ch: 'A', .. }
    ));
    s.apply_record(&record(5, parse_record(&saved).unwrap().data))
        .unwrap();
    assert_eq!(text(&s), expected);
}

/// Save acknowledges the existing message first; the opaque payload contains the restored screen rather than error text.
#[test]
fn save_clears_message_before_snapshot_and_partial_fallback_restores_full_sba() {
    let limits = DisplayLimits::default();
    let mut s = state(limits);
    let initial = text(&s);
    s.apply_record(&record(2, &[4, 0x21, 0xc1])).unwrap();
    let a = s.apply_record(&record(2, &[4, 3, 0, 0, 0, 0, 0])).unwrap();
    assert!(
        a.effects
            .iter()
            .any(|e| matches!(e, Effect::ErrorMessage(false)))
    );
    assert_eq!(text(&s), initial);
    assert_eq!(
        s.acknowledge_message().unwrap_err(),
        DisplayError::NotAwaitingMessage
    );
    let bytes = reply(&a.effects);
    s.apply_record(&record(2, &[4, 17, 0, 0, 0xc2])).unwrap();
    s.apply_record(&record(5, parse_record(&bytes).unwrap().data))
        .unwrap();
    assert_eq!(text(&s), initial);
}
