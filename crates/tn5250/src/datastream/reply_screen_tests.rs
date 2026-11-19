//! Native screen-format targets are numeric RAM-only observations; no source runtime is a normal-test dependency.
use super::*;
use crate::{
    datastream::{DisplayConfig, DisplayState},
    screen::geometry::Geometry,
    terminal_type::ScreenSize,
};
use serde_json::Value;
/// RLE represents exact byte facts; expected bytes are never obtained from the native formatter.
fn expand(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|v| {
            std::iter::repeat_n(
                v[1].as_u64().unwrap() as u8,
                v[0].as_u64().unwrap() as usize,
            )
        })
        .collect()
}
/// Load the measured physical input directly, with no new public state-injection API.
fn state(row: &Value) -> DisplayState {
    let limits = DisplayLimits::default();
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size27x132,
        },
        limits,
    )
    .unwrap();
    let geometry = Geometry::new(
        row["rows"].as_u64().unwrap() as usize,
        row["cols"].as_u64().unwrap() as usize,
        &limits.screen,
    )
    .unwrap();
    s.frame
        .resize_flat(geometry, 0, &limits, &mut Ledger::new(limits, 0).unwrap())
        .unwrap();
    let host = expand(&row["host_rle"]);
    let nls = expand(&row["nls_rle"]);
    assert_eq!(host.len(), geometry.len());
    assert_eq!(nls.len(), geometry.len());
    for (index, cell) in s.frame.cells.iter_mut().enumerate() {
        cell.host = host[index];
        cell.nls = match nls[index] {
            0 => None,
            129 => Some(NlsMarker::Begin),
            128 => Some(NlsMarker::End),
            _ => panic!("invalid numeric marker"),
        };
    }
    s.frame.controls.opcode = 2;
    s
}
/// All six families, both geometries, literal FF and NLS tails compare full logical records, including final-row metadata quirks.
#[test]
fn two_hundred_eighty_eight_measured_screen_records_preserve_eight_tail_exceptions() {
    let data: Value =
        serde_json::from_str(include_str!("../../tests/data/display-screen-read.json")).unwrap();
    let rows = data["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 288);
    let mut source_equal = 0;
    let mut preserved = 0;
    for row in rows {
        let mut s = state(row);
        let mut effects = Effects::new();
        screen_read(
            &mut s.frame,
            row["kind"].as_u64().unwrap() as u8,
            939,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap(),
            &mut effects,
            &crate::datastream::transaction::Aux::default(),
        )
        .unwrap();
        let values = effects.into_boxed();
        assert_eq!(values.len(), 1);
        let Effect::SendRecord(bytes) = &values[0] else {
            panic!("real record required")
        };
        let expected = expand(&row["expected_native_rle"]);
        assert_eq!(
            bytes.as_slice(),
            expected,
            "kind {} variant {} alt {} path {} route {}",
            row["kind"],
            row["variant"],
            row["alternate"],
            row["path"],
            row["route"]
        );
        let source = expand(&row["logical_source_rle"]);
        if source == expected {
            source_equal += 1;
        } else {
            preserved += 1;
            assert_eq!(expected.len(), source.len() + 13);
            assert_eq!(
                row["native_information_preserving_rows"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        }
    }
    assert_eq!((source_equal, preserved), (280, 8));
}
/// No screen reply allocates an output owner until its complete record, effect slot and both passes fit.
#[test]
fn screen_record_exact_capacity_and_cumulative_resources_are_independent() {
    let data: Value =
        serde_json::from_str(include_str!("../../tests/data/display-screen-read.json")).unwrap();
    let row = &data["rows"][0];
    for exact in [false, true] {
        let mut s = state(row);
        let expected = expand(&row["expected_native_rle"]);
        let limits = DisplayLimits {
            max_reply_bytes: expected.len() - usize::from(!exact),
            ..s.limits
        };
        let mut effects = Effects::new();
        let result = screen_read(
            &mut s.frame,
            0x62,
            939,
            &limits,
            &mut Ledger::new(limits, 0).unwrap(),
            &mut effects,
            &crate::datastream::transaction::Aux::default(),
        );
        assert_eq!(result.is_ok(), exact);
        if !exact {
            assert!(matches!(
                result,
                Err(DisplayError::Limit {
                    resource: D::ReplyBytes,
                    ..
                })
            ));
        }
    }
    let resource = D::WorkingBytes;
    let exact_cost = 1920 + 1930 + size_of::<Effect>();
    for exact in [false, true] {
        let mut s = state(row);
        let limits = DisplayLimits {
            max_working_bytes: exact_cost - usize::from(!exact),
            ..s.limits
        };
        let mut effects = Effects::new();
        let result = screen_read(
            &mut s.frame,
            0x62,
            939,
            &limits,
            &mut Ledger::new(limits, 0).unwrap(),
            &mut effects,
            &crate::datastream::transaction::Aux::default(),
        );
        assert_eq!(result.is_ok(), exact);
        if !exact {
            assert!(matches!(result,Err(DisplayError::Limit{resource:r,..})if r==resource));
        }
    }
    for max in [7690, 7691] {
        let mut s = state(row);
        let limits = DisplayLimits {
            screen: crate::screen::limits::ScreenLimits {
                max_work: max,
                ..s.limits.screen
            },
            ..s.limits
        };
        let mut effects = Effects::new();
        let result = screen_read(
            &mut s.frame,
            0x62,
            939,
            &limits,
            &mut Ledger::new(limits, 0).unwrap(),
            &mut effects,
            &crate::datastream::transaction::Aux::default(),
        );
        assert_eq!(result.is_ok(), max == 7691);
    }
    let mut s = state(row);
    let limits = DisplayLimits {
        max_effects: 1,
        ..s.limits
    };
    let mut ledger = Ledger::new(limits, 0).unwrap();
    let mut effects = Effects::new();
    screen_read(
        &mut s.frame,
        0x62,
        939,
        &limits,
        &mut ledger,
        &mut effects,
        &crate::datastream::transaction::Aux::default(),
    )
    .unwrap();
    assert!(matches!(
        screen_read(
            &mut s.frame,
            0x62,
            939,
            &limits,
            &mut ledger,
            &mut effects,
            &crate::datastream::transaction::Aux::default()
        ),
        Err(DisplayError::Limit {
            resource: D::Effects,
            ..
        })
    ));
    let mut s = state(row);
    let mut ledger = Ledger::new(s.limits, 0).unwrap();
    let mut effects = Effects::new();
    screen_read(
        &mut s.frame,
        0x64,
        939,
        &s.limits,
        &mut ledger,
        &mut effects,
        &crate::datastream::transaction::Aux::default(),
    )
    .unwrap();
    let first = ledger.screen.used(R::Work);
    screen_read(
        &mut s.frame,
        0x64,
        939,
        &s.limits,
        &mut ledger,
        &mut effects,
        &crate::datastream::transaction::Aux::default(),
    )
    .unwrap();
    assert_eq!(ledger.screen.used(R::Work), first * 2 + 1);
}
/// Queue replies use cursor3 before WCC2 moves back to IC2; both observed entry paths share the exact result.
#[test]
fn two_hundred_forty_queued_aid_targets_match_body_and_footer_state() {
    let data: Value =
        serde_json::from_str(include_str!("../../tests/data/display-queued-aid.json")).unwrap();
    let rows = data["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 240);
    for row in rows {
        let mut s = super::tests::state(37);
        super::tests::sample(&mut s, &row["queued"]);
        s.frame.controls.keyboard_locked = true;
        s.frame.controls.ic = Some(2);
        s.frame.controls.pending_aid = row["aid"].as_u64().unwrap() as u8;
        s.frame.controls.pf_keys = std::array::from_fn(|i| row["pf"][i].as_u64().unwrap() as u8);
        s.frame.fields = vec![crate::datastream::frame::FrameField {
            order: 0,
            spec: super::tests::spec(2, 4, 0x4800, false, None),
            either_active: false,
            exit_ready: false,
            word_wrap: false,
            pointer_aid: None,
            highlight: None,
        }]
        .into_boxed_slice();
        let record = gds::build_record(
            2,
            &[4, row["read"].as_u64().unwrap() as u8, 0, 8],
            Default::default(),
        )
        .unwrap();
        let a = s.apply_record(&record).unwrap();
        assert_eq!(a.effects.len(), 1);
        let Effect::SendRecord(bytes) = &a.effects[0] else {
            panic!("queued reply required")
        };
        assert_eq!(
            gds::parse_record(bytes.as_slice()).unwrap().data,
            super::tests::expected_body(row)
        );
        assert_eq!(
            s.frame.controls.cursor,
            row["after"]["cursor"].as_u64().unwrap() as usize
        );
        assert_eq!(
            s.frame.controls.keyboard_locked,
            row["after"]["locked"].as_bool().unwrap()
        );
        assert_eq!(s.frame.controls.pending_read, 0);
        assert!(!s.frame.controls.read_pending);
        assert_eq!(s.frame.controls.pending_aid, 0);
    }
}
/// All34 direct keys use the same special/PF decision; header-only names cannot be synthesized as queued AIDs.
#[test]
fn direct_aid_prefix_rules_and_saved_byte_domain_are_closed() {
    use crate::aid_keys::{AidKey, aid_key_for_code};
    let mut direct = 0;
    for key in AidKey::ALL {
        let Some(aid) = key.code() else {
            continue;
        };
        direct += 1;
        for pf in [[0, 0, 0], [255, 255, 255]] {
            let mut s = super::tests::state(37);
            s.frame.controls.master_mdt = true;
            s.frame.controls.pending_read = 0x42;
            s.frame.controls.pf_keys = pf;
            s.frame.fields = vec![crate::datastream::frame::FrameField {
                order: 0,
                spec: super::tests::spec(2, 1, 0x4800, false, None),
                either_active: false,
                exit_ready: false,
                word_wrap: false,
                pointer_aid: None,
                highlight: None,
            }]
            .into_boxed_slice();
            s.frame.cells[2].host = 193;
            let mut e = Effects::new();
            aid_reply(
                &mut s.frame,
                ReplyAid::Key(aid),
                37,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap(),
                &mut e,
                &crate::datastream::transaction::Aux::default(),
            )
            .unwrap();
            let body = super::tests::body(e);
            let special = matches!(
                key,
                AidKey::Clear
                    | AidKey::PA1
                    | AidKey::PA2
                    | AidKey::PA3
                    | AidKey::Help
                    | AidKey::Print
                    | AidKey::RecordBackspace
            );
            let function = key.as_str().starts_with('F');
            assert_eq!(
                body.len(),
                if special || (function && pf == [255; 3]) {
                    3
                } else {
                    4
                }
            );
            assert_eq!(body[2], aid);
        }
    }
    assert_eq!(direct, 34);
    let s = super::tests::state(37);
    let payload = super::super::saved::encode(
        &s.frame,
        super::super::saved::Region::full(&s.frame),
        s.config,
        &s.limits,
        &mut Ledger::new(s.limits, 0).unwrap(),
    )
    .unwrap();
    for aid in 0..=255u8 {
        let mut value = payload.clone();
        value[40] = aid;
        let result = super::super::saved::plan(
            &value,
            s.config,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap(),
            s.frame.physical_len(),
        );
        assert_eq!(
            result.is_ok(),
            aid == 0 || aid_key_for_code(aid).is_some(),
            "saved AID {aid}"
        );
    }
}
/// Busy prefixes never drain queued AIDs; resume drains once and later parser/resource failure preserves every queued control.
#[test]
fn queued_reply_waits_for_ack_and_failures_preserve_original_queue() {
    let mut s = super::tests::state(37);
    s.frame.controls.pending_aid = 0xf1;
    s.frame.controls.ic = Some(2);
    let first = gds::build_record(
        2,
        &[4, 0x21, 193, 4, 17, 0, 0, 194, 4, 0x42, 0, 8],
        Default::default(),
    )
    .unwrap();
    let a = s.apply_record(&first).unwrap();
    assert_eq!(
        a.progress,
        crate::datastream::apply::Progress::AwaitingMessageAck
    );
    assert!(!a.effects.iter().any(|e| matches!(e, Effect::SendRecord(_))));
    assert_eq!(s.frame.controls.pending_aid, 0); // WEC initKeyboard actually clears any already queued AID.
    // Seed a real retained queue at the already-suspended point; this is private invariant testing, not a public input stub.
    s.frame.controls.pending_aid = 0xf1;
    s.frame.controls.pending_read = 0x42;
    s.frame.controls.read_pending = true;
    let a = s.acknowledge_message().unwrap();
    assert_eq!(
        a.effects
            .iter()
            .filter(|e| matches!(e, Effect::SendRecord(_)))
            .count(),
        1
    );
    assert_eq!(s.frame.controls.pending_aid, 0);
    for invalid in [false, true] {
        let mut s = super::tests::state(37);
        s.frame.controls.pending_aid = 0xf1;
        s.frame.controls.pending_read = 0x42;
        let before = s.frame.controls.cursor;
        if !invalid {
            s.limits.max_reply_bytes = 12;
        }
        let bytes = gds::build_record(
            2,
            if invalid {
                &[4, 0xff][..]
            } else {
                &[4, 0x42, 0, 0][..]
            },
            Default::default(),
        )
        .unwrap();
        assert!(s.apply_record(&bytes).is_err());
        assert_eq!(s.frame.controls.pending_aid, 0xf1);
        assert_eq!(s.frame.controls.pending_read, 0x42);
        assert_eq!(s.frame.controls.cursor, before);
    }
}
/// Only a completed processCommand owns the queued footer; unrelated GDS controls and direct Save do not flush it.
#[test]
fn non_command_records_and_standalone_ack_do_not_drain_a_queue() {
    for opcode in [0, 10, 11, 12, 4] {
        let mut s = super::tests::state(37);
        s.frame.controls.pending_aid = 0xf1;
        s.frame.controls.pending_read = 0x42;
        s.frame.controls.read_pending = true;
        let a = s
            .apply_record(
                &gds::build_record(
                    opcode,
                    if opcode == 4 {
                        &[4, 2, 0, 0][..]
                    } else {
                        &[][..]
                    },
                    Default::default(),
                )
                .unwrap(),
            )
            .unwrap();
        assert_eq!(s.frame.controls.pending_aid, 0xf1);
        assert_eq!(
            s.frame.controls.pending_read,
            if opcode == 10 { 0 } else { 0x42 }
        );
        let sends: Vec<_> = a
            .effects
            .iter()
            .filter_map(|e| {
                if let Effect::SendRecord(bytes) = e {
                    Some(gds::parse_record(bytes.as_slice()).unwrap())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(sends.len(), usize::from(matches!(opcode, 4 | 10)));
        if opcode == 4 {
            assert!(sends[0].data.starts_with(&[4, 18]));
        }
        if opcode == 10 {
            assert!(sends[0].data.is_empty());
        }
    }
    let mut s = super::tests::state(37);
    s.apply_record(&gds::build_record(2, &[4, 0x21, 193], Default::default()).unwrap())
        .unwrap();
    s.frame.controls.pending_aid = 0xf1;
    s.frame.controls.pending_read = 0x42;
    s.frame.controls.read_pending = true;
    let a = s.acknowledge_message().unwrap();
    assert!(!a.effects.iter().any(|e| matches!(e, Effect::SendRecord(_))));
    assert_eq!(s.frame.controls.pending_aid, 0xf1);
    assert_eq!(s.frame.controls.pending_read, 0x42);
}

/// Empty screen GDS bodies skip processCommand entirely, including its context reset and queued-AID footer.
#[test]
fn empty_screen_gds_records_preserve_queued_state_and_command_context() {
    for opcode in [8, 13, 14, 15, 16, 17] {
        let mut s = super::tests::state(37);
        s.frame.controls.pending_aid = 0xf1;
        s.frame.controls.pending_read = 0x42;
        s.frame.controls.read_pending = true;
        s.frame.controls.keyboard_changed = true;
        s.frame.controls.pending_cc2 = 0x40;
        s.frame.controls.last_cc1 = 3;
        s.frame.controls.last_cc2 = 8;
        let a = s
            .apply_record(&gds::build_record(opcode, &[], Default::default()).unwrap())
            .unwrap();
        assert!(a.effects.is_empty());
        assert_eq!(s.frame.controls.pending_aid, 0xf1);
        assert_eq!(s.frame.controls.pending_read, 0x42);
        assert!(s.frame.controls.read_pending);
        assert!(s.frame.controls.keyboard_changed);
        assert_eq!(s.frame.controls.pending_cc2, 0x40);
        assert_eq!(
            (s.frame.controls.last_cc1, s.frame.controls.last_cc2),
            (3, 8)
        );
        assert_eq!(s.frame.controls.opcode, opcode);
    }
}
