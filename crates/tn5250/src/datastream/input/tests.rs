//! Public dispatcher regressions use synthetic records and immutable numeric facts, never an external runtime.
use super::super::{
    DisplayConfig, DisplayState,
    effects::Effect,
    error::{DisplayError, DisplayResource},
    limits::DisplayLimits,
};
use super::*;
use crate::{
    protocol::gds::{self, RecordOptions},
    terminal_type::ScreenSize,
};

/// Every setup enters through the same logical-record API used by consumers.
fn record(body: &[u8]) -> Vec<u8> {
    gds::build_record(2, body, RecordOptions::default()).unwrap()
}

/// A frontend receives format flags from the same owner as the native key/field validation.
#[test]
fn local_editor_metadata_preserves_native_home_ca_and_field_runtime() {
    let mut display = state(0x4000, 0);
    display.frame.controls.home = 2;
    display.frame.controls.cursor_move_input = true;
    display.frame.controls.pf_keys = [0x80, 1, 4];
    display.frame.fields[0].word_wrap = true;
    display.frame.fields[0].either_active = true;
    display.frame.fields[0].exit_ready = false;
    let status = display.input_status();
    assert_eq!(status.home, 2);
    assert!(status.cursor_input_only);
    assert_eq!(
        status
            .command_attention
            .iter()
            .enumerate()
            .filter_map(|(i, &active)| active.then_some(i + 1))
            .collect::<Vec<_>>(),
        [3, 9, 24]
    );
    let fields: Vec<_> = display.input_fields().collect();
    assert_eq!(
        fields,
        [FieldInputInfo {
            start: 2,
            length: 4,
            word_wrap: true,
            either_active: true,
            exit_ready: false
        }]
    );
}
/// Normal unlocked fields retain actual host bytes and READ context without public test setters.
fn state(ffw: u16, pending: u8) -> DisplayState {
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size27x132,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    let mut body = vec![
        4,
        64,
        4,
        17,
        0,
        8,
        17,
        1,
        2,
        29,
        (ffw >> 8) as u8,
        ffw as u8,
        32,
        0,
        4,
        19,
        1,
        3,
    ];
    if pending != 0 {
        body.extend([4, pending, 0, 0]);
    }
    s.apply_record(&record(&body)).unwrap();
    s
}
/// Logical replies omit transport EOR; source capture fixtures retain it only for their transport-owner evidence.
fn sent(a: &InputApplied) -> Vec<Vec<u8>> {
    a.applied
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::SendRecord(b) => Some(b.as_slice().to_vec()),
            _ => None,
        })
        .collect()
}
/// Safe numeric state comparisons deliberately avoid formatting private screen values.
fn runtime(s: &DisplayState, row: &serde_json::Value) {
    let c = &s.frame.controls;
    assert_eq!(c.cursor, row["cursor"].as_u64().unwrap() as usize);
    assert_eq!(c.keyboard_locked, row["locked"].as_bool().unwrap());
    assert_eq!(c.error_mode, row["error_mode"].as_bool().unwrap());
    assert_eq!(c.error_help, row["error_help_mode"].as_bool().unwrap());
    assert_eq!(
        c.pending_read,
        u8::try_from(row["pending_read"].as_u64().unwrap()).unwrap()
    );
    assert_eq!(
        c.pending_aid,
        u8::try_from(row["pending_aid"].as_u64().unwrap()).unwrap()
    );
}
/// All public AID names have a real queue/header path or the explicit T9 boundary, including the header-only keys.
#[test]
fn every_aid_has_actual_queue_or_header_and_sysreq_is_explicit() {
    for key in AidKey::ALL {
        let mut s = state(0x4000, 0);
        let before = s.input_status();
        let result = s.input(InputAction::Aid(key));
        if key == AidKey::SysReq {
            let a = result.unwrap();
            assert!(a.applied.status.sysreq);
            assert!(sent(&a).is_empty());
            assert_ne!(s.input_status().cursor, before.cursor);
            continue;
        }
        let a = result.unwrap();
        assert_eq!(a.outcome, InputOutcome::Accepted);
        assert_eq!(a.applied.status, s.input_status());
        if let Some(code) = key.code() {
            assert!(sent(&a).is_empty());
            assert_eq!(s.frame.controls.pending_aid, code);
            assert!(s.input_status().locked);
        } else {
            let records = sent(&a);
            assert_eq!(records.len(), 1);
            let parsed = gds::parse_record(&records[0]).unwrap();
            assert_eq!(parsed.opcode, 0);
            assert!(parsed.data.is_empty());
            assert_eq!(parsed.flag2, 0);
            assert_eq!(parsed.raw_flag1, if key == AidKey::Attn { 64 } else { 2 });
            assert_eq!(s.input_status().locked, key == AidKey::TestRequest);
        }
    }
}
/// Prefix-only keys still validate current mandatory fill; normal READ send does not execute queued WCC footers.
#[test]
fn direct_read_replies_share_serializer_without_clearing_old_queued_aid_or_wcc_footer() {
    let mut s = state(0x4800, 0x42);
    s.frame.controls.last_cc2 = 8;
    s.frame.controls.pending_aid = 0xf1;
    let a = s.input(InputAction::Aid(AidKey::Enter)).unwrap();
    let bytes = sent(&a);
    let parsed = gds::parse_record(&bytes[0]).unwrap();
    assert_eq!(parsed.data, [1, 3, 0xf1, 0x40, 0x40, 0x40, 0x40]);
    assert_eq!(s.frame.controls.pending_read, 0);
    assert!(!s.frame.controls.read_pending);
    assert_eq!(s.frame.controls.pending_aid, 0xf1);
    assert!(s.input_status().locked);
    for key in [AidKey::PA1, AidKey::PA2, AidKey::PA3, AidKey::Print] {
        let mut s = state(0x4807, 0x42);
        s.frame.cells[2].host = 0xc1;
        let a = s.input(InputAction::Aid(key)).unwrap();
        assert_eq!(
            a.outcome,
            InputOutcome::Rejected(InputRejection::Operator(20))
        );
        assert_eq!(s.frame.controls.pending_read, 0x42);
        assert!(!s.input_status().locked);
    }
}
/// Gate priority distinguishes locked Reset/TestRequest from the allowed Attn and error-mode Reset paths.
#[test]
fn lock_help_and_host_error_gates_preserve_early_return_state() {
    let mut s = state(0x4000, 0);
    s.frame.controls.keyboard_locked = true;
    s.frame.controls.error_help = true;
    s.frame.controls.field_exited = true;
    for action in [
        InputAction::Key(InputKey::Reset),
        InputAction::Aid(AidKey::TestRequest),
        InputAction::Character('A'),
    ] {
        let a = s.input(action).unwrap();
        assert_eq!(a.outcome, InputOutcome::Ignored(InputBlock::Locked));
        assert!(s.frame.controls.field_exited);
        assert!(sent(&a).is_empty());
    }
    s.frame.controls.error_help = false;
    let a = s.input(InputAction::Aid(AidKey::Attn)).unwrap();
    assert_eq!(sent(&a).len(), 1);
    assert!(s.input_status().locked);
    let mut s = state(0x4000, 0);
    s.apply_record(&record(&[4, 0x21, 0xf0])).unwrap();
    assert!(s.aux.message.is_some());
    assert!(s.pending.is_none());
    s.frame.controls.field_exited = true;
    let a = s.input(InputAction::Character('A')).unwrap();
    assert_eq!(a.outcome, InputOutcome::Ignored(InputBlock::HostError));
    assert!(a.applied.effects.iter().any(|e| matches!(e, Effect::Alarm)));
    assert!(s.frame.controls.error_mode && s.frame.controls.field_exited);
    s.frame.controls.keyboard_locked = true;
    let a = s.input(InputAction::Key(InputKey::Reset)).unwrap();
    assert_eq!(a.outcome, InputOutcome::Accepted);
    assert!(
        !s.frame.controls.error_mode && !s.frame.controls.error_help && !s.input_status().locked
    );
    assert!(s.aux.message.is_none());
}
/// Operator help without a saved message can be released by Reset/arrows; other keys do not dispatch.
#[test]
fn operator_help_release_has_no_notawaiting_error_and_noncharacters_clear_field_exited() {
    for release in [
        InputKey::Reset,
        InputKey::Left,
        InputKey::Right,
        InputKey::Up,
        InputKey::Down,
    ] {
        let mut s = state(0x4300, 0);
        let a = s.input(InputAction::Character('A')).unwrap();
        assert_eq!(
            a.outcome,
            InputOutcome::Rejected(InputRejection::Operator(9))
        );
        assert!(s.aux.message.is_none());
        s.frame.controls.field_exited = true;
        let blocked = s.input(InputAction::Key(InputKey::ToggleInsert)).unwrap();
        assert_eq!(
            blocked.outcome,
            InputOutcome::Ignored(InputBlock::AwaitingHelp)
        );
        assert!(s.frame.controls.field_exited);
        s.input(InputAction::Key(release)).unwrap();
        assert!(!s.input_status().awaiting_help);
        assert!(!s.frame.controls.field_exited);
    }
}
/// ErrorText is a separate private lifetime, not saved-message contents or the next command's bytes.
#[test]
fn help_capture_zero_padding_escape_retention_and_command_boundaries() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/data/display-error-help.json")).unwrap();
    for row in data
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["route"] == 0 && r["scenario"].as_u64().unwrap() <= 10)
    {
        let scenario = row["scenario"].as_u64().unwrap();
        let mut s = state(0x4000, 0x42);
        // The Source probe seeds every case; nonzero previous digits distinguish zero padding from accidental retention.
        s.apply_record(&record(&[4, 0x21, 0xf1, 0xf2, 0xf3, 0xf4]))
            .unwrap();
        s.acknowledge_message().unwrap();
        let mut body = vec![4, if scenario >= 8 { 0x22 } else { 0x21 }];
        body.extend(
            row["payload"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u8),
        );
        s.apply_record(&record(&body)).unwrap();
        if scenario == 7 {
            // Source's later Help packet proves the retained identifier even while native continuation requires explicit acknowledgement.
            assert_eq!(
                s.frame.controls.error_text.packed(),
                [
                    row["sent"][0][10].as_u64().unwrap() as u8,
                    row["sent"][0][11].as_u64().unwrap() as u8,
                ]
            );
            assert!(s.pending.is_some());
            continue;
        }
        let a = s.input(InputAction::Aid(AidKey::Help)).unwrap();
        let bytes = sent(&a);
        assert_eq!(bytes.len(), 1);
        let expected = row["sent"][0].as_array().unwrap();
        let expected: Vec<u8> = expected
            .iter()
            .take(expected.len() - 2)
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        assert_eq!(bytes[0], expected);
        assert!(s.frame.controls.error_help);
        assert!(!s.frame.controls.error_mode);
        let debug = format!("{:?}", s.frame.controls.error_text);
        assert_eq!(debug, "ErrorText([redacted])");
    }
    let mut s = state(0x4000, 0);
    s.apply_record(&record(&[4, 0x21, 0xf0, 4, 17, 0, 8]))
        .unwrap();
    assert_eq!(s.frame.controls.error_text.packed(), [0, 0]);
    assert!(matches!(
        s.input(InputAction::Aid(AidKey::Help)),
        Err(DisplayError::Busy)
    ));
}
/// Saved payloads never rewind ErrorText, and ordinary CU/CF/Reset preserve its independent lifetime.
#[test]
fn error_text_is_not_in_native_saved_subset_or_clear_lifetimes() {
    let mut s = state(0x4000, 0);
    s.apply_record(&record(&[4, 0x21, 0xf1, 0xf2, 0xf3, 0xf4]))
        .unwrap();
    s.acknowledge_message().unwrap();
    let saved = s.apply_record(&record(&[4, 2])).unwrap();
    let saved = saved
        .effects
        .iter()
        .find_map(|e| match e {
            Effect::SendRecord(b) => Some(gds::parse_record(b.as_slice()).unwrap().data.to_vec()),
            _ => None,
        })
        .unwrap();
    s.apply_record(&record(&[4, 0x21, 0xf5, 0xf6, 0xf7, 0xf8]))
        .unwrap();
    s.acknowledge_message().unwrap();
    for body in [&[4, 64][..], &[4, 80][..], saved.as_slice()] {
        s.apply_record(&record(body)).unwrap();
        assert_eq!(s.frame.controls.error_text.packed(), [0x56, 0x78]);
    }
    s.input(InputAction::Key(InputKey::Reset)).unwrap();
    assert_eq!(s.frame.controls.error_text.packed(), [0x56, 0x78]);
}
/// Per-input allocation/command/output checks include ignored publication; failures never commit a partial character or notification.
#[test]
fn resource_errors_roll_back_accepted_and_ignored_candidates_and_wrapper_ownership() {
    let mut s = state(0x4000, 0);
    let old = s.input_status();
    let host = s.frame.cells[2].host;
    s.limits.max_commands = 0;
    assert!(matches!(
        s.input(InputAction::Character('A')),
        Err(DisplayError::Limit {
            resource: DisplayResource::Commands,
            ..
        })
    ));
    assert_eq!(s.input_status(), old);
    assert_eq!(s.frame.cells[2].host, host);
    s.limits.max_commands = 1;
    s.limits.max_input_bytes = 0;
    assert!(s.input(InputAction::Character('A')).is_err());
    assert_eq!(s.frame.cells[2].host, host);
    s.limits.max_input_bytes = 4;
    s.limits.screen.max_cells = 0;
    s.frame.controls.keyboard_locked = true;
    let old = s.input_status();
    assert!(s.input(InputAction::Key(InputKey::Delete)).is_err());
    assert_eq!(s.input_status(), old);
    let mut s = state(0x4000, 0);
    let old = s.input_status();
    s.limits.screen.max_cells = 0;
    assert!(s.input(InputAction::Character('A')).is_err());
    assert_eq!(s.input_status(), old);
    assert_eq!(s.frame.cells[2].host, 0);
    assert!(!s.frame.controls.master_mdt && !s.frame.fields[0].spec.ffw.modified());
    let mut s = state(0x4000, 0);
    s.limits.max_reply_bytes = 9;
    let old = s.input_status();
    assert!(s.input(InputAction::Aid(AidKey::Attn)).is_err());
    assert_eq!(s.input_status(), old);
    let mut s = state(0x4000, 0);
    s.limits.max_effects = 0;
    let old = s.input_status();
    assert!(s.input(InputAction::Character('一')).is_err());
    assert_eq!(s.input_status(), old);
    assert_eq!(s.frame.cells[2].host, 0);
    let mut s = state(0x4000, 0);
    let original = s.owned_bytes().unwrap();
    s.limits.max_working_bytes = original * 2;
    let old = s.input_status();
    assert!(s.input(InputAction::Key(InputKey::ToggleInsert)).is_err());
    assert_eq!(s.input_status(), old);
}
/// A domain refusal after successful character commit retains that character and MDT, unlike an infrastructure Err.
#[test]
fn accepted_character_survives_mandatory_departure_rejection() {
    let mut s = state(0x4000, 0);
    // F76 has a distinct next field: returning to the same sole field correctly exempts the departure guard.
    s.apply_record(&record(&[
        4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 0x40, 7, 32, 0, 3, 0xc1, 0, 0, 17, 1, 8, 29, 0x40, 0, 32,
        0, 3, 0, 0, 0, 19, 1, 5, 4, 0x42, 0, 0,
    ]))
    .unwrap();
    let a = s.input(InputAction::Character('B')).unwrap();
    assert_eq!(
        a.outcome,
        InputOutcome::Rejected(InputRejection::Operator(20))
    );
    assert_eq!(s.frame.cells[4].host, 0xc2);
    assert_eq!(s.frame.controls.cursor, 2);
    assert!(s.frame.controls.master_mdt && s.frame.fields[0].spec.ffw.modified());
}
/// All typed actions reach their real helpers; safe diagnostics never contain the submitted character.
#[test]
fn typed_api_has_safe_debug_and_active_coordinate_boundaries() {
    assert!(!format!("{:?}", InputAction::Character('秘')).contains('秘'));
    let mut s = state(0x4000, 0);
    let before = s.input_status();
    assert!(s.input(InputAction::MoveTo { row: 24, column: 0 }).is_err());
    assert_eq!(s.input_status(), before);
    s.input(InputAction::MoveTo { row: 0, column: 3 }).unwrap();
    assert_eq!(s.input_status().cursor, 3);
    s.input(InputAction::Key(InputKey::ToggleInsert)).unwrap();
    assert!(s.input_status().insert);
    let a = s.input(InputAction::Character('A')).unwrap();
    assert_eq!(a.outcome, InputOutcome::Accepted);
    assert!(!format!("{a:?}").contains("Character('A')"));
}
/// The actual public AID path agrees with all 96 immutable field/prefix/queue observations; transport escaping remains a different owner.
#[test]
fn measured_aid_matrix_matches_complete_logical_replies_and_pending_state() {
    let rows: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/data/display-aid-input.json")).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 96);
    for row in rows.as_array().unwrap() {
        let pending = row["pending"].as_u64().unwrap() as u8;
        let mut s = state(0x4800, pending);
        s.apply_record(&record(&[4, 17, 0, 8, 17, 1, 3, 0xc1, 0, 0xc2, 0]))
            .unwrap();
        s.frame.controls.cursor = 2;
        let code = row["aid"].as_u64().unwrap() as u8;
        let key = match code {
            0xf2 => AidKey::Attn,
            0x3d => AidKey::TestRequest,
            _ => crate::aid_keys::aid_key_for_code(code).unwrap(),
        };
        let a = s.input(InputAction::Aid(key)).unwrap();
        runtime(&s, &row["after_aid"]);
        let expected: Vec<Vec<u8>> = row["sent"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let r = r.as_array().unwrap();
                r[..r.len() - 2]
                    .iter()
                    .map(|v| v.as_u64().unwrap() as u8)
                    .collect()
            })
            .collect();
        assert_eq!(sent(&a), expected);
        if pending == 0 {
            let a = s.apply_record(&record(&[4, 0x42, 0, 0])).unwrap();
            let actual: Vec<Vec<u8>> = a
                .effects
                .iter()
                .filter_map(|e| match e {
                    Effect::SendRecord(b) => Some(b.as_slice().to_vec()),
                    _ => None,
                })
                .collect();
            let expected: Vec<Vec<u8>> = row["later_sent"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let r = r.as_array().unwrap();
                    r[..r.len() - 2]
                        .iter()
                        .map(|v| v.as_u64().unwrap() as u8)
                        .collect()
                })
                .collect();
            assert_eq!(actual, expected);
            runtime(&s, &row["after_later_read"]);
        }
    }
}
/// Synthetic dispatcher keys are translated inside tests only; the public API never accepts Java numeric keycodes.
fn gate_action(row: &serde_json::Value) -> InputAction {
    let key = row["key"].as_u64().unwrap();
    if row["character"] == true {
        return InputAction::Character(char::from_u32(key as u32).unwrap());
    }
    match key {
        63740 => InputAction::Key(InputKey::Reset),
        63735 => InputAction::Key(InputKey::ToggleInsert),
        63737 => InputAction::Aid(AidKey::Attn),
        63694 => InputAction::Aid(AidKey::TestRequest),
        63693 => InputAction::Aid(AidKey::Help),
        1006 => InputAction::Key(InputKey::Left),
        9 => InputAction::Key(InputKey::Tab),
        127 => InputAction::Key(InputKey::Delete),
        10 => InputAction::Aid(AidKey::Enter),
        63739 => InputAction::Key(InputKey::FieldExit),
        _ => panic!("unexpected numeric fixture key"),
    }
}
/// All 72 measured gate states compare public status and logical replies, without treating uncaptured Source alarms as absent.
#[test]
fn measured_gate_priority_matches_locked_error_and_help_states() {
    let rows: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/data/display-input-gates.json")).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 72);
    for row in rows.as_array().unwrap() {
        let mode = row["mode"].as_u64().unwrap();
        let mut s = state(0x4300, 0x42);
        if matches!(mode, 2 | 3) {
            s.apply_record(&record(&[4, 0x21, 0xf0, 0xf0, 0xf0, 0xf1]))
                .unwrap();
        }
        s.frame.controls.keyboard_locked = row["before"]["locked"].as_bool().unwrap();
        s.frame.controls.error_help = row["before"]["error_help_mode"].as_bool().unwrap();
        s.frame.controls.cursor = 2;
        let a = s.input(gate_action(row)).unwrap();
        runtime(&s, &row["after"]);
        let expected: Vec<Vec<u8>> = row["sent"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let r = r.as_array().unwrap();
                r[..r.len() - 2]
                    .iter()
                    .map(|v| v.as_u64().unwrap() as u8)
                    .collect()
            })
            .collect();
        assert_eq!(sent(&a), expected, "mode={mode} key={}", row["key"]);
    }
}
/// SOH-PF suppresses only the error, not the global mandatory relocation; start-zero violations remain represented by Option.
#[test]
fn global_mandatory_and_soh_pf_keep_cursor_side_effects_including_start_zero() {
    for start in [0, 2] {
        for masked in [false, true] {
            let mut s = state(0x4008, 0x42);
            s.frame.fields[0].spec.start = start;
            s.frame.fields[0].spec.input_len = 4;
            s.frame.controls.master_mdt = true;
            s.frame.controls.cursor = 13;
            s.frame.controls.pf_keys = [0, 0, u8::from(masked)];
            let a = s.input(InputAction::Aid(AidKey::F1)).unwrap();
            assert_eq!(s.frame.controls.cursor, start);
            assert_eq!(
                a.outcome,
                if masked {
                    InputOutcome::Accepted
                } else {
                    InputOutcome::Rejected(InputRejection::Operator(7))
                }
            );
            if masked {
                let records = sent(&a);
                assert_eq!(
                    gds::parse_record(&records[0]).unwrap().data,
                    [1, (start + 1) as u8, 0x31]
                );
            } else {
                assert_eq!(s.frame.controls.pending_read, 0x42);
            }
        }
    }
}
/// The measured footer table exercises declaration order, bypass gaps, row wrapping, tie-right choice and processed-only hint clearing.
#[test]
fn measured_cursor_input_footer_matches_all_128_rows() {
    let rows: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-cursor-input-footer.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 128);
    for row in rows.as_array().unwrap() {
        let enabled = row["enabled"] == 1;
        let mut body = vec![4, 64, 4, 17, 0, 8, 1, 1, if enabled { 16 } else { 0 }];
        for (start, len, ffw) in [
            (2usize, 4usize, 0x4000u16),
            (10, 3, 0x6000),
            (82, 4, 0x4000),
            (90, 4, 0x4000),
            (164, 4, 0x4000),
        ] {
            body.extend([
                17,
                (start / 80 + 1) as u8,
                (start % 80) as u8,
                29,
                (ffw >> 8) as u8,
                ffw as u8,
                32,
                0,
                len as u8,
            ]);
            body.extend(std::iter::repeat_n(0, len));
        }
        body.extend([19, 1, 3, 4, 0x42, 0, 0]);
        let mut s = state(0x4000, 0);
        s.apply_record(&record(&body)).unwrap();
        assert_eq!(s.frame.fields.len(), 5);
        s.frame.controls.cursor = row["cursor"].as_u64().unwrap() as usize;
        s.frame.controls.vertical_hint = Some(83);
        let key = match row["key"].as_u64().unwrap() {
            1004 => InputKey::Up,
            1005 => InputKey::Down,
            1006 => InputKey::Left,
            1007 => InputKey::Right,
            _ => unreachable!(),
        };
        let a = s.input(InputAction::Key(key)).unwrap();
        assert_eq!(a.outcome, InputOutcome::Accepted);
        assert_eq!(
            s.input_status().cursor,
            row["after_cursor"].as_u64().unwrap() as usize,
            "enabled={enabled} key={key:?} origin={}",
            row["cursor"]
        );
        assert_eq!(
            s.frame.controls.vertical_hint,
            if enabled { None } else { Some(83) }
        );
    }
}
/// Across empty rows the Source comparator retains the original flat target; replacing it with the candidate row's column changes the selected field.
#[test]
fn measured_empty_row_footer_retains_original_signed_distance_in_all_48_rows() {
    let rows: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-cursor-input-gap-footer.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 48);
    for row in rows.as_array().unwrap() {
        let enabled = row["enabled"] == 1;
        let mut body = vec![4, 64, 4, 17, 0, 8, 1, 1, if enabled { 16 } else { 0 }];
        for (start, len, ffw) in [
            (2usize, 4usize, 0x4000u16),
            (10, 3, 0x6000),
            (82, 4, 0x4000),
            (90, 4, 0x4000),
        ] {
            body.extend([
                17,
                (start / 80 + 1) as u8,
                (start % 80) as u8,
                29,
                (ffw >> 8) as u8,
                ffw as u8,
                32,
                0,
                len as u8,
            ]);
            body.extend(std::iter::repeat_n(0, len));
        }
        body.extend([19, 1, 3, 4, 0x42, 0, 0]);
        let mut s = state(0x4000, 0);
        s.apply_record(&record(&body)).unwrap();
        assert_eq!(s.frame.fields.len(), 4);
        s.frame.controls.cursor = row["cursor"].as_u64().unwrap() as usize;
        s.frame.controls.vertical_hint = Some(83);
        let key = match row["key"].as_u64().unwrap() {
            1004 => InputKey::Up,
            1005 => InputKey::Down,
            1006 => InputKey::Left,
            1007 => InputKey::Right,
            _ => unreachable!(),
        };
        let a = s.input(InputAction::Key(key)).unwrap();
        assert_eq!(a.outcome, InputOutcome::Accepted);
        assert_eq!(
            s.input_status().cursor,
            row["after_cursor"].as_u64().unwrap() as usize,
            "enabled={enabled} key={key:?} origin={}",
            row["cursor"]
        );
        assert_eq!(
            s.frame.controls.vertical_hint,
            if enabled { None } else { Some(83) }
        );
    }
}
/// Rejected editing keys retain a desired caret hint except the Source-defined processed EraseField/Input paths.
#[test]
fn refused_edits_obey_operation_specific_processed_footer_lifetimes() {
    for (key, ffw, cursor, code, processed) in [
        (InputKey::Delete, 0x6000, 2, 101, false),
        (InputKey::Backspace, 0x6000, 3, 101, false),
        (InputKey::EraseEof, 0x6000, 2, 5, false),
        (InputKey::EraseField, 0x6000, 2, 5, true),
        (InputKey::FieldExit, 0x4008, 2, 33, false),
        (InputKey::FieldPlus, 0x4008, 2, 33, false),
        (InputKey::FieldMinus, 0x4008, 2, 33, false),
        (InputKey::Dup, 0x4000, 2, 25, false),
        (InputKey::FieldMark, 0x4000, 2, 25, false),
    ] {
        let mut s = state(ffw, 0);
        s.frame.controls.cursor = cursor;
        s.frame.controls.cursor_move_input = true;
        s.frame.controls.vertical_hint = Some(83);
        let a = s.input(InputAction::Key(key)).unwrap();
        assert_eq!(
            a.outcome,
            InputOutcome::Rejected(InputRejection::Operator(code)),
            "{key:?}"
        );
        assert_eq!(
            s.frame.controls.vertical_hint,
            if processed { None } else { Some(83) },
            "{key:?}"
        );
    }
    for key in [InputKey::Delete, InputKey::Backspace, InputKey::EraseEof] {
        let mut s = state(0x4000, 0);
        s.frame.controls.cursor = 20;
        s.frame.controls.cursor_move_input = true;
        s.frame.controls.vertical_hint = Some(83);
        let a = s.input(InputAction::Key(key)).unwrap();
        assert!(matches!(a.outcome, InputOutcome::Rejected(_)));
        assert_eq!(s.frame.controls.vertical_hint, Some(83));
    }
    for key in [
        InputKey::Delete,
        InputKey::EraseEof,
        InputKey::EraseField,
        InputKey::EraseInput,
    ] {
        let mut s = state(0x4800, 0);
        s.frame.controls.cursor_move_input = true;
        s.frame.controls.vertical_hint = Some(83);
        let a = s.input(InputAction::Key(key)).unwrap();
        assert_eq!(a.outcome, InputOutcome::Accepted);
        assert_eq!(s.frame.controls.vertical_hint, None);
    }
}
/// Rejection after an accepted completion/AID handoff is processed; refusal of the completion primitive itself is not.
#[test]
fn accepted_completion_retains_processed_metadata_through_later_refusal() {
    for auto in [false, true] {
        let mut s = state(0x4000, 0);
        s.apply_record(&record(&[
            4,
            64,
            4,
            17,
            0,
            8,
            17,
            1,
            2,
            29,
            0x40,
            if auto { 0x87 } else { 7 },
            32,
            0,
            3,
            0xc1,
            0,
            0,
            17,
            1,
            8,
            29,
            0x40,
            0,
            32,
            0,
            3,
            0,
            0,
            0,
            19,
            1,
            5,
            4,
            0x42,
            0,
            0,
        ]))
        .unwrap();
        s.frame.controls.cursor_move_input = true;
        s.frame.controls.vertical_hint = Some(83);
        let a = s.input(InputAction::Character('B')).unwrap();
        assert_eq!(
            a.outcome,
            InputOutcome::Rejected(InputRejection::Operator(20))
        );
        assert_eq!(s.frame.cells[4].host, 0xc2);
        assert_eq!(s.frame.controls.cursor, 2);
        assert_eq!(
            s.frame.controls.vertical_hint,
            if auto { None } else { Some(83) }
        );
    }
    let rows: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/data/display-auto-enter.json")).unwrap();
    for key in [InputKey::FieldPlus, InputKey::FieldExit] {
        let row = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["scenario"] == 8 && r["route"] == 0)
            .unwrap();
        let body: Vec<u8> = row["initial_body"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        let mut s = state(0x4000, 0);
        s.apply_record(&record(&body)).unwrap();
        s.frame.controls.cursor_move_input = true;
        s.frame.controls.vertical_hint = Some(83);
        let a = s.input(InputAction::Key(key)).unwrap();
        assert_eq!(
            a.outcome,
            InputOutcome::Rejected(InputRejection::Operator(20))
        );
        assert_eq!(s.frame.controls.vertical_hint, None);
        assert_eq!(s.frame.controls.cursor, 2);
    }
    let mut s = state(0x4000, 0);
    s.apply_record(&record(&[
        4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 0x50, 7, 32, 0, 4, 0xc1, 0, 0, 0, 17, 1, 8, 29, 0x40, 0,
        32, 0, 3, 0, 0, 0, 19, 1, 5,
    ]))
    .unwrap();
    s.frame.controls.cursor_move_input = true;
    s.frame.controls.vertical_hint = Some(83);
    let a = s.input(InputAction::Key(InputKey::Dup)).unwrap();
    assert_eq!(
        a.outcome,
        InputOutcome::Rejected(InputRejection::Operator(20))
    );
    assert_eq!(s.frame.cells[4].host, 0x1c);
    assert_eq!(s.frame.controls.vertical_hint, None);
}

/// F100's independent Source observations distinguish identical operator packets by their actual completion stage and footer lifetime.
#[test]
fn measured_refusal_stages_preserve_all_16_source_hint_and_reply_targets() {
    let rows: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-input-processed.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 16);
    for row in rows.as_array().unwrap() {
        let body: Vec<u8> = row["initial_body"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| u8::try_from(value.as_u64().unwrap()).unwrap())
            .collect();
        let mut s = state(0x4000, 0);
        s.apply_record(&record(&body)).unwrap();
        s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
        s.frame.controls.vertical_hint = Some(83);
        let key = row["key"].as_u64().unwrap();
        let action = if row["character"].as_bool().unwrap() {
            InputAction::Character(char::from_u32(u32::try_from(key).unwrap()).unwrap())
        } else {
            InputAction::Key(match key {
                127 => InputKey::Delete,
                8 => InputKey::Backspace,
                63739 => InputKey::EraseEof,
                63731 => InputKey::EraseField,
                63697 => InputKey::FieldExit,
                63699 => InputKey::Dup,
                _ => unreachable!(),
            })
        };
        let actual = s.input(action).unwrap();
        runtime(&s, &row["after"]);
        let hint = row["hint"].as_u64().unwrap() as usize;
        assert_eq!(s.frame.controls.vertical_hint, (hint != 0).then_some(hint));
        let expected: Vec<Vec<u8>> = row["sent"]
            .as_array()
            .unwrap()
            .iter()
            .map(|packet| {
                let bytes: Vec<u8> = packet
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| u8::try_from(value.as_u64().unwrap()).unwrap())
                    .collect();
                assert_eq!(&bytes[bytes.len() - 2..], &[255, 239]);
                bytes[..bytes.len() - 2].to_vec()
            })
            .collect();
        assert_eq!(sent(&actual), expected);
        let code = expected[0][11];
        assert_eq!(
            actual.outcome,
            InputOutcome::Rejected(InputRejection::Operator(code))
        );
        for (cell, value) in s
            .frame
            .cells
            .iter()
            .zip(row["after"]["HostPlane"].as_array().unwrap())
        {
            assert_eq!(u64::from(cell.host), value.as_u64().unwrap());
        }
    }
}

/// F101 distinguishes current-field checks from prefix-only/PF reply shape and from an explicit exit bit alone.
#[test]
fn measured_current_aid_checks_match_all_40_source_targets() {
    let rows: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-aid-current-checks.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 40);
    for row in rows.as_array().unwrap() {
        let body: Vec<u8> = row["initial_body"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
            .collect();
        let mut s = state(0x4000, 0);
        s.apply_record(&record(&body)).unwrap();
        let seed = s.input(InputAction::Character('1')).unwrap();
        assert_eq!(seed.outcome, InputOutcome::Accepted);
        runtime(&s, &row["before"]);
        assert!(!s.frame.fields[0].exit_ready);
        let aid = AidKey::ALL
            .into_iter()
            .find(|key| key.code().map(u64::from) == row["aid"].as_u64())
            .unwrap();
        let a = s.input(InputAction::Aid(aid)).unwrap();
        runtime(&s, &row["after"]);
        let expected: Vec<Vec<u8>> = row["sent"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let r = r.as_array().unwrap();
                r[..r.len() - 2]
                    .iter()
                    .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
                    .collect()
            })
            .collect();
        assert_eq!(sent(&a), expected);
        assert_eq!(
            a.outcome,
            if expected[0][7] == 1 {
                InputOutcome::Rejected(InputRejection::Operator(expected[0][11]))
            } else {
                InputOutcome::Accepted
            }
        );
    }
}

#[test]
fn standalone_word_wrap_matches_source_plain_edits_on_both_geometries() {
    let cases = [
        (
            "type",
            20,
            "818181408282828240000083838383408484848400000000000000000000",
        ),
        (
            "delete",
            2,
            "818182828282400000000083838383408484848400000000000000000000",
        ),
        (
            "insert",
            7,
            "818181e7e7e7e74000000082828282408383838300000000000000000000",
        ),
        (
            "backspace",
            14,
            "818181408282828240000083838300000000000000000000000000000000",
        ),
        (
            "long",
            26,
            "818283848586878889919293949596979899a2a3a4a5a6a7a8a900000000",
        ),
        (
            "spaces",
            21,
            "818181404082828282404040838383834084848484000000000000000000",
        ),
        (
            "eof",
            4,
            "818181400000000000000000000000000000000000000000000000000000",
        ),
    ];
    for (cols, row, size) in [
        (80, 5, ScreenSize::Size24x80),
        (132, 7, ScreenSize::Size27x132),
    ] {
        for (operation, expected_cursor, expected_host) in cases {
            let mut state = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: size,
                },
                DisplayLimits::default(),
            )
            .unwrap();
            if cols == 132 {
                state.apply_record(&record(&[4, 0x20, 0])).unwrap();
            }
            let col = cols - 10;
            let start = (usize::from(row) - 1) * cols + col - 1;
            let independent = (usize::from(row) + 1) * cols + 8;
            state
                .apply_record(&record(&[
                    4,
                    0x11,
                    0,
                    8,
                    0x11,
                    row,
                    u8::try_from(col - 1).unwrap(),
                    0x1d,
                    0x40,
                    0,
                    0x86,
                    0x80,
                    0x20,
                    0,
                    30,
                    0x11,
                    row + 2,
                    8,
                    0x1d,
                    0x40,
                    0,
                    0x20,
                    0,
                    4,
                    0xe2,
                    0xe3,
                ]))
                .unwrap();
            state.frame.controls.cursor = start;
            let input = |state: &mut DisplayState, action| {
                let result = state.input(action).unwrap();
                assert_eq!(
                    result.outcome,
                    InputOutcome::Accepted,
                    "{cols} {operation} {action:?}"
                );
            };
            let text = match operation {
                "long" => "abcdefghijklmnopqrstuvwxyz",
                "spaces" => "aaa  bbbb   cccc dddd",
                "insert" => "aaa bbbb cccc",
                _ => "aaa bbbb cccc dddd",
            };
            for ch in text.chars() {
                input(&mut state, InputAction::Character(ch));
            }
            match operation {
                "delete" => {
                    state.frame.controls.cursor = start + 2;
                    for _ in 0..2 {
                        input(&mut state, InputAction::Key(InputKey::Delete));
                    }
                }
                "insert" => {
                    state.frame.controls.cursor = start + 3;
                    input(&mut state, InputAction::Key(InputKey::ToggleInsert));
                    for ch in "XXXX".chars() {
                        input(&mut state, InputAction::Character(ch));
                    }
                }
                "backspace" => {
                    for _ in 0..6 {
                        input(&mut state, InputAction::Key(InputKey::Backspace));
                    }
                }
                "eof" => {
                    state.frame.controls.cursor = start + 4;
                    input(&mut state, InputAction::Key(InputKey::EraseEof));
                }
                _ => {}
            }
            let (pairs, remainder) = expected_host.as_bytes().as_chunks::<2>();
            assert!(remainder.is_empty());
            let expected = pairs
                .iter()
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect::<Vec<_>>();
            let actual = state.frame.cells[start..start + 30]
                .iter()
                .map(|cell| cell.host)
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "{cols} {operation}");
            assert_eq!(
                state.frame.controls.cursor,
                start + expected_cursor,
                "{cols} {operation}"
            );
            assert!(state.frame.fields[0].spec.ffw.modified());
            assert!(!state.frame.fields[1].spec.ffw.modified());
            assert_eq!(state.frame.cells[independent].host, 0xe2);
        }
    }
}

#[test]
fn word_wrap_overflow_keeps_the_accepted_edit_and_next_field() {
    let mut state = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    state
        .apply_record(&record(&[
            4, 0x11, 0, 8, 0x11, 5, 69, 0x1d, 0x40, 0, 0x86, 0x80, 0x20, 0, 12, 0xc1, 0x40, 0xc2,
            0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xd1, 0xd2, 0x11, 7, 9, 0x1d, 0x40, 0, 0x20,
            0, 2, 0xe2,
        ]))
        .unwrap();
    let edited = 4 * 80 + 79;
    state.frame.controls.cursor = edited;
    let outcome = state.input(InputAction::Character('Q')).unwrap();
    assert_eq!(outcome.outcome, InputOutcome::Accepted);
    assert_eq!(outcome.applied.status.cursor, edited + 1);
    let start = edited - 10;
    assert_eq!(
        state.frame.cells[start..start + 12]
            .iter()
            .map(|cell| cell.host)
            .collect::<Vec<_>>(),
        [
            0xc1, 0x40, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xd8, 0xd2
        ]
    );
    assert_eq!(state.frame.cells[6 * 80 + 9].host, 0xe2);
    assert!(state.frame.fields[0].spec.ffw.modified());
    assert!(!state.frame.fields[1].spec.ffw.modified());
}

#[test]
fn word_wrap_does_not_break_a_shifted_run_at_a_physical_row_edge() {
    let mut state = DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    state
        .apply_record(&record(&[
            4, 0x11, 0, 8, 0x11, 5, 69, 0x1d, 0x40, 0, 0x82, 0x80, 0x86, 0x80, 0x20, 0, 30,
        ]))
        .unwrap();
    let start = 4 * 80 + 69;
    state.frame.controls.cursor = start;
    for ch in "AA BB 一二三四 CC DD".chars() {
        let result = state.input(InputAction::Character(ch)).unwrap();
        assert_eq!(result.outcome, InputOutcome::Accepted);
    }
    assert_eq!(state.frame.controls.cursor, start + 22);
    assert_eq!(
        state.frame.cells[start..start + 22]
            .iter()
            .map(|cell| cell.host)
            .collect::<Vec<_>>(),
        [
            0xc1, 0xc1, 0x40, 0xc2, 0xc2, 0x40, 14, 0x45, 0x41, 0x45, 0x42, 0x45, 0x43, 0x45, 0x44,
            15, 0x40, 0xc3, 0xc3, 0x40, 0xc4, 0xc4
        ]
    );
}

fn continued_wrap_state(wide: bool, reversed: bool, ccsid: u32) -> (DisplayState, [usize; 3]) {
    let (cols, row, size) = if wide {
        (132, 7, ScreenSize::Size27x132)
    } else {
        (80, 5, ScreenSize::Size24x80)
    };
    let mut state = DisplayState::new(
        DisplayConfig {
            ccsid,
            alternate: size,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    if wide {
        state.apply_record(&record(&[4, 0x20, 0])).unwrap();
    }
    let mut body = vec![4, 0x11, 0, 8, 0x11, row, 8, 0x1d, 0x40, 0];
    if crate::terminal_type::is_dbcs_ccsid(ccsid) {
        body.extend([0x82, 0x80]);
    }
    body.extend([
        0x86,
        0x80,
        0x86,
        1,
        0x20,
        0,
        11,
        0x11,
        row + 1,
        8,
        0x1d,
        0x40,
        0,
        0x20,
        0,
        4,
        0xe2,
        0xe3,
    ]);
    if reversed {
        body.extend([0x11, row + 4, 8, 0x1d, 0x40, 0, 0x86, 3, 0x20, 0, 9]);
    }
    body.extend([
        0x11,
        row + 2,
        8,
        0x1d,
        0x40,
        0,
        0x86,
        2,
        0x20,
        0,
        if reversed { 10 } else { 19 },
    ]);
    assert!(
        state
            .apply_record(&record(&body))
            .unwrap()
            .effects
            .is_empty()
    );
    let start = (usize::from(row) - 1) * cols + 8;
    state.frame.controls.cursor = start;
    (state, [start, start + cols, start + 2 * cols])
}

#[test]
fn continued_word_wrap_keeps_registration_order_and_the_independent_field() {
    for wide in [false, true] {
        for reversed in [false, true] {
            let (mut state, [head, independent, tail]) = continued_wrap_state(wide, reversed, 37);
            for ch in "aaa bbbb cccc dddd".chars() {
                assert_eq!(
                    state.input(InputAction::Character(ch)).unwrap().outcome,
                    InputOutcome::Accepted
                );
            }
            let bytes = |start, len| {
                state.frame.cells[start..start + len]
                    .iter()
                    .map(|cell| cell.host)
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                bytes(head, 11),
                [0x81, 0x81, 0x81, 0x40, 0x82, 0x82, 0x82, 0x82, 0x40, 0, 0]
            );
            let data = [0x83, 0x83, 0x83, 0x83, 0x40, 0x84, 0x84, 0x84, 0x84];
            if reversed {
                let middle = tail + 2 * state.frame.geometry.cols();
                assert_eq!(bytes(middle, 9), data);
                assert_eq!(bytes(tail, 10), [0; 10]);
                assert_eq!(state.frame.controls.cursor, tail);
            } else {
                assert_eq!(bytes(tail, 9), data);
                assert_eq!(state.frame.controls.cursor, tail + 9);
            }
            assert_eq!(bytes(independent, 2), [0xe2, 0xe3]);
            assert!(!state.frame.fields[1].spec.ffw.modified());
        }
    }
}

#[test]
fn host_ebcdic_word_wrap_reflows_but_keeps_cursor_mdt_and_record_continuation() {
    for wide in [false, true] {
        for continued in [false, true] {
            let message = [
                0x81, 0x81, 0x81, 0x40, 0x82, 0x82, 0x82, 0x82, 0x40, 0x83, 0x83, 0x83, 0x83, 0x40,
                0x84, 0x84, 0x84, 0x84,
            ];
            let (mut state, [mut start, _, mut next]) = continued_wrap_state(wide, false, 37);
            let cols = state.frame.geometry.cols();
            let row = if wide { 7 } else { 5 };
            let mut col = 9;
            if !continued {
                col = u8::try_from(cols - 10).unwrap();
                let geometry = if wide {
                    &[4, 0x20, 0][..]
                } else {
                    &[4, 0x40][..]
                };
                state.apply_record(&record(geometry)).unwrap();
                state
                    .apply_record(&record(&[
                        4,
                        0x11,
                        0,
                        8,
                        0x11,
                        row,
                        col - 1,
                        0x1d,
                        0x40,
                        0,
                        0x86,
                        0x80,
                        0x20,
                        0,
                        30,
                    ]))
                    .unwrap();
                start = (usize::from(row) - 1) * cols + usize::from(col) - 1;
                next = start + 11;
            }
            state.frame.controls.cursor = start + 3;
            let mut body = vec![
                4,
                0x11,
                0,
                8,
                0x11,
                if continued { row + 2 } else { row },
                col,
                0x15,
                0,
                u8::try_from(message.len() + 6).unwrap(),
                0xd9,
                0x54,
                0x80,
                0,
            ];
            body.extend(message);
            body.extend([0x11, row - 1, 2, 0xf9]);
            let result = state.apply_record(&record(&body)).unwrap();
            assert!(result.effects.is_empty());
            let bytes = |at, len| {
                state.frame.cells[at..at + len]
                    .iter()
                    .map(|cell| cell.host)
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                bytes(start, 11),
                [0x81, 0x81, 0x81, 0x40, 0x82, 0x82, 0x82, 0x82, 0x40, 0, 0]
            );
            assert_eq!(bytes(next, 9), message[9..]);
            assert_eq!(state.frame.controls.cursor, start + 3);
            assert!(!state.frame.controls.master_mdt);
            assert_eq!(
                state.frame.cells[(usize::from(row) - 2) * cols + 1].host,
                0xf9
            );
        }
    }
}

#[test]
fn continued_word_wrap_keeps_each_open_dbcs_run_complete() {
    for wide in [false, true] {
        let (mut state, [head, _, tail]) = continued_wrap_state(wide, false, 939);
        for ch in "AA BB 一二三四 CC DD".chars() {
            assert_eq!(
                state.input(InputAction::Character(ch)).unwrap().outcome,
                InputOutcome::Accepted
            );
        }
        let bytes = |at, len| {
            state.frame.cells[at..at + len]
                .iter()
                .map(|cell| cell.host)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            bytes(head, 11),
            [0xc1, 0xc1, 0x40, 0xc2, 0xc2, 0x40, 14, 0x45, 0x41, 15, 0]
        );
        assert_eq!(
            bytes(tail, 14),
            [
                14, 0x45, 0x42, 0x45, 0x43, 0x45, 0x44, 15, 0x40, 0xc3, 0xc3, 0x40, 0xc4, 0xc4
            ]
        );
        assert_eq!(state.frame.controls.cursor, tail + 14);
    }
}
