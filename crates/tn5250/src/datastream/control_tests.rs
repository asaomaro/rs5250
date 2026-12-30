//! Saved independent numeric facts and direct transaction assertions; no ACS/Node execution occurs here.
use super::{
    DisplayConfig, DisplayState,
    apply::Progress,
    effects::Effect,
    error::{DisplayError, DisplayResource as D, UnsupportedFeature},
    limits::DisplayLimits,
};
use crate::{
    protocol::gds::{RecordOptions, build_record},
    terminal_type::ScreenSize,
};
use serde_json::Value;
/// Small synthetic native configuration avoids a public raw-state mutation API.
fn state() -> DisplayState {
    DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap()
}
/// Every test sends real complete GDS records.
fn rec(body: &[u8]) -> Vec<u8> {
    build_record(2, body, RecordOptions::default()).unwrap()
}
/// Expand saved RLE numeric data without consulting native output.
fn plane(row: &Value, key: &str) -> Vec<u16> {
    row[key]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| {
            std::iter::repeat_n(
                r[1].as_u64().unwrap() as u16,
                r[0].as_u64().unwrap() as usize,
            )
        })
        .collect()
}
/// Host bytes, physical MDT and field metadata have independent expectations after overwrites and CF.
fn compare(s: &DisplayState, row: &Value) {
    assert_eq!(
        s.frame
            .cells
            .iter()
            .map(|c| u16::from(c.host))
            .collect::<Vec<_>>(),
        plane(row, "HostPlane"),
        "host {}",
        row["id"]
    );
    let physical = plane(row, "FieldPlane");
    for (i, c) in s.frame.cells.iter().enumerate() {
        assert_eq!(c.input_mdt, physical[i] & 1 != 0, "MDT {} @{i}", row["id"]);
    }
    let fields = s
        .frame
        .fields
        .iter()
        .map(|f| {
            vec![
                f.spec.start,
                f.spec.start + f.spec.len - 1,
                usize::from(f.spec.ffw.raw()),
            ]
        })
        .collect::<Vec<_>>();
    assert_eq!(
        fields,
        serde_json::from_value::<Vec<Vec<usize>>>(row["fields"].clone()).unwrap(),
        "fields {}",
        row["id"]
    );
    for (actual, key) in [
        (s.frame.controls.cursor, "cursor"),
        (s.frame.controls.write_address, "sba"),
        (usize::from(s.frame.controls.pending_read), "pending_read"),
        (usize::from(s.frame.controls.read_imm), "read_imm"),
        (usize::from(s.frame.controls.pending_cc2), "pendingCCbyte2"),
    ] {
        assert_eq!(
            actual,
            row[key].as_u64().unwrap() as usize,
            "{key} {}",
            row["id"]
        );
    }
    assert_eq!(
        s.frame.controls.keyboard_locked,
        row["keyboardLocked"].as_bool().unwrap(),
        "lock {}",
        row["id"]
    );
}
/// All WCC octets are checked with and without actual MDT fields, not just representative groups.
#[test]
fn saved_wcc_and_mdt_lifecycle_cover_actual_physical_bits() {
    for (data, clear, expected) in [
        (
            include_str!("../../tests/data/display-wcc-controls.json"),
            true,
            521usize,
        ),
        (
            include_str!("../../tests/data/display-wcc-mdt.json"),
            true,
            256,
        ),
        (
            include_str!("../../tests/data/display-mdt-lifecycle.json"),
            false,
            14,
        ),
    ] {
        let data: Value = serde_json::from_str(data).unwrap();
        let cases = data.get("cases").unwrap_or(&data).as_array().unwrap();
        assert_eq!(cases.len(), expected);
        for row in cases {
            let mut s = state();
            if clear {
                s.apply_record(&rec(&[4, 64])).unwrap();
            }
            let body = serde_json::from_value::<Vec<u8>>(row["input"].clone()).unwrap();
            let result = s.apply_record(&rec(&body));
            if row["sense_code"].as_u64().unwrap() != 0 || !row["exception"].is_null() {
                assert!(result.is_err(), "{}", row["id"]);
            } else {
                result.unwrap_or_else(|e| panic!("{}: {e}", row["id"]));
                compare(&s, row);
            }
        }
    }
}
/// GDS prelude happens once; cancel bytes keep flag2 zero and READ alternate send paths clear their latch.
#[test]
fn saved_gds_control_latches_and_real_cancel_reply() {
    let rows: Value =
        serde_json::from_str(include_str!("../../tests/data/display-gds-control.json")).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 17);
    for row in rows.as_array().unwrap() {
        let mut s = state();
        s.apply_record(&rec(&[4, 66, 0, 0, 4, 114])).unwrap();
        let op = row["opcode"].as_u64().unwrap() as u8;
        let mut record = build_record(op, &[4, 17, 0, 0], RecordOptions::default()).unwrap();
        record[7] = row["flag1"].as_u64().unwrap() as u8;
        let a = s.apply_record(&record).unwrap();
        assert_eq!(
            u64::from(s.frame.controls.pending_read),
            row["pending"].as_u64().unwrap()
        );
        assert_eq!(
            u64::from(s.frame.controls.read_imm),
            row["readImmediate"].as_u64().unwrap()
        );
        if op == 10 {
            assert!(!s.frame.controls.read_pending);
            assert!(
                matches!(&a.effects[..],[Effect::SendRecord(bytes)] if bytes.as_slice()==[0,10,18,160,0,0,4,0,0,10])
            );
        } else {
            assert_eq!(a.effects.len(), usize::from(matches!(op, 6 | 7 | 11 | 12)));
        }
    }
}
/// Empty GDS immediate bodies still enter processCommand and discard the previous command context.
#[test]
fn wcc_order_and_empty_immediate_command_context_are_explicit() {
    let mut s = state();
    let applied = s.apply_record(&rec(&[4, 17, 0, 7])).unwrap();
    assert!(matches!(
        &applied.effects[..],
        [
            Effect::MessageWaiting(false),
            Effect::MessageWaiting(true),
            Effect::Alarm
        ]
    ));
    for opcode in [6, 7] {
        let mut s = state();
        s.frame.controls.keyboard_changed = true;
        s.frame.controls.pending_cc2 = 7;
        s.frame.controls.preprocessed = true;
        let bytes = build_record(opcode, &[], RecordOptions::default()).unwrap();
        let applied = s.apply_record(&bytes).unwrap();
        assert!(!s.frame.controls.keyboard_changed);
        assert_eq!(s.frame.controls.pending_cc2, 0);
        assert!(!s.frame.controls.preprocessed);
        assert!(matches!(&applied.effects[..], [Effect::SendRecord(_)]));
    }
}
/// Pending field reads retain their state; immediate field and screen reads emit actual records.
#[test]
fn pending_reads_and_immediate_lifetimes_are_distinct() {
    let mut s = state();
    let a = s
        .apply_record(&rec(&[
            4, 66, 3, 5, 4, 82, 7, 9, 4, 130, 11, 13, 4, 131, 4, 131, 4, 114, 4, 131,
        ]))
        .unwrap();
    assert_eq!(s.frame.controls.pending_read, 130);
    assert_eq!(
        (s.frame.controls.last_cc1, s.frame.controls.last_cc2),
        (11, 13)
    );
    assert_eq!(a.effects.len(), 3);
    assert_eq!(s.frame.controls.read_imm, 114);
    let mut s = state();
    let a = s
        .apply_record(&rec(&[4, 98, 4, 100, 4, 102, 4, 104, 4, 106, 4, 108]))
        .unwrap();
    assert_eq!(a.effects.len(), 6);
}
/// The saved message subset restores home/physical cells/pending42, while error IC changes cursor but not home.
#[test]
fn saved_message_cases_restore_only_the_observed_subset() {
    let rows: Value =
        serde_json::from_str(include_str!("../../tests/data/display-message.json")).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 6);
    for row in rows.as_array().unwrap() {
        let mut s = state();
        let read = row["read"].as_u64().unwrap() as u8;
        s.apply_record(&rec(&[
            4, 64, 4, 17, 0, 8, 17, 2, 2, 29, 64, 0, 32, 0, 4, 193, 194, 195, 196, 19, 2, 3, 4,
            read, 0, 0,
        ]))
        .unwrap();
        assert_eq!(
            s.frame
                .cells
                .iter()
                .map(|c| u16::from(c.host))
                .collect::<Vec<_>>(),
            plane(&row["before"], "HostPlane")
        );
        let mut body = vec![4, 33];
        if row["ic"] == 1 {
            body.extend([19, 24, 10]);
        }
        body.extend([240, 240, 240, 241]);
        let a = s.apply_record(&rec(&body)).unwrap();
        assert_eq!(a.progress, Progress::Complete);
        assert!(matches!(&a.effects[..], [Effect::ErrorMessage(true)]));
        assert_eq!(s.frame.controls.home, 82);
        for key in ["error", "after"] {
            if key == "after" {
                s.acknowledge_message().unwrap();
            }
            let actual = &row[key];
            assert_eq!(
                s.frame
                    .cells
                    .iter()
                    .map(|c| u16::from(c.host))
                    .collect::<Vec<_>>(),
                plane(actual, "HostPlane")
            );
            assert_eq!(
                s.frame.controls.cursor,
                actual["cursor"].as_u64().unwrap() as usize
            );
            assert_eq!(
                u64::from(s.frame.controls.pending_read),
                actual["pendingRead"].as_u64().unwrap()
            );
            assert_eq!(
                s.frame.controls.ic.map(|v| v as i64).unwrap_or(-1),
                actual["ic"].as_i64().unwrap()
            );
        }
        assert!(matches!(
            s.acknowledge_message(),
            Err(DisplayError::NotAwaitingMessage)
        ));
    }
}
/// Prefix output is committed once; missing WCC operands are rejected before a message wait.
#[test]
fn continuation_is_owned_busy_atomic_and_does_not_flush_deferred_wcc() {
    let mut s = state();
    let mut bytes = rec(&[
        4, 17, 0, 4, 193, 4, 33, 240, 240, 240, 241, 4, 17, 0, 8, 194,
    ]);
    let a = s.apply_record(&bytes).unwrap();
    assert_eq!(a.progress, Progress::AwaitingMessageAck);
    assert!(matches!(&a.effects[..], [Effect::ErrorMessage(true)]));
    assert_eq!(s.frame.cells[0].host, 193);
    assert_eq!(s.frame.controls.pending_cc2 & 4, 4);
    let ptr = s.pending.as_ref().unwrap().tape.as_ptr();
    bytes.fill(0);
    assert!(matches!(
        s.apply_record(&rec(&[4, 64])),
        Err(DisplayError::Busy)
    ));
    let a = s.acknowledge_message().unwrap();
    assert_eq!(a.progress, Progress::Complete);
    assert!(matches!(
        &a.effects[..],
        [Effect::ErrorMessage(false), Effect::Alarm]
    ));
    assert_eq!(s.frame.cells[0].host, 194);
    assert!(!s.frame.controls.keyboard_locked);
    assert!(s.pending.is_none());
    assert!(!ptr.is_null());
    let mut s = state();
    s.apply_record(&rec(&[4, 33, 240, 240, 240, 241])).unwrap();
    for body in [vec![4, 17], vec![4, 17, 0]] {
        assert!(matches!(
            s.apply_record(&rec(&body)),
            Err(DisplayError::Truncated { .. })
        ));
        assert!(s.pending.is_none());
        assert!(s.aux.message.is_some());
    }
}
/// Multiple waits share one tape and cumulative limits while output Cells remains a per-projection bound.
#[test]
fn repeated_waits_reuse_tape_but_do_not_reset_work_commands_or_effects() {
    let mut s = state();
    s.limits.max_commands = 4;
    s.limits.max_effects = 4;
    s.limits.screen.max_cells = 1920;
    let bytes = rec(&[
        4, 33, 240, 240, 240, 241, 4, 17, 0, 0, 193, 4, 33, 240, 240, 240, 242, 4, 17, 0, 0, 194,
    ]);
    assert_eq!(
        s.apply_record(&bytes).unwrap().progress,
        Progress::AwaitingMessageAck
    );
    let ptr = s.pending.as_ref().unwrap().tape.as_ptr();
    assert_eq!(
        s.acknowledge_message().unwrap().progress,
        Progress::AwaitingMessageAck
    );
    assert_eq!(s.pending.as_ref().unwrap().tape.as_ptr(), ptr);
    assert_eq!(
        s.acknowledge_message().unwrap().progress,
        Progress::Complete
    );
    assert_eq!(s.frame.cells[0].host, 194);
    let mut s = state();
    s.limits.max_effects = 2;
    s.apply_record(&bytes).unwrap();
    let before = s.frame.cells.to_vec();
    let before_offset = s.pending.as_ref().unwrap().tape.as_ptr();
    let error = s.acknowledge_message().unwrap_err();
    assert!(matches!(error, DisplayError::ContinuationFailed { .. }));
    assert!(s.frame.cells == before.into_boxed_slice());
    assert_eq!(s.pending.as_ref().unwrap().tape.as_ptr(), before_offset);
    assert!(s.aux.message.is_some());
    let mut s = state();
    s.limits.max_commands = 3;
    s.apply_record(&bytes).unwrap();
    assert!(matches!(
        s.acknowledge_message(),
        Err(DisplayError::ContinuationFailed {
            cause: super::error::ContinuationFailure::Limit {
                resource: D::Commands,
                ..
            }
        })
    ));
    assert!(s.aux.message.is_some());
    let mut s = state();
    s.limits.max_commands = 0;
    assert!(matches!(
        s.apply_record(&rec(&[4, 64])),
        Err(DisplayError::Limit {
            resource: D::Commands,
            ..
        })
    ));
}
/// New unsupported features remain explicit and message geometry changes cannot partially restore or resize.
#[test]
fn message_boundaries_refuse_nested_truncated_and_geometry_changes() {
    let mut s = state();
    for body in [vec![4, 33], vec![4, 34, 1, 1]] {
        assert!(matches!(
            s.apply_record(&rec(&body)),
            Err(DisplayError::Truncated { .. })
        ));
        assert!(s.aux.message.is_none());
    }
    s.apply_record(&rec(&[4, 33, 240, 240, 240, 241])).unwrap();
    assert!(matches!(
        s.apply_record(&rec(&[4, 33, 240, 240, 240, 241])),
        Err(DisplayError::UnsupportedFeature(
            UnsupportedFeature::NestedMessage
        ))
    ));
    s.config.alternate = ScreenSize::Size27x132;
    s.apply_record(&rec(&[4, 32, 0])).unwrap();
    assert_eq!(s.frame.cells.len(), 3564);
    assert!(s.aux.message.is_none());
    s.apply_record(&rec(&[4, 64])).unwrap();
    assert_eq!(s.frame.cells.len(), 1920);
    s.apply_record(&rec(&[4, 33, 240, 240, 240, 241])).unwrap();
    assert!(s.aux.message.is_some());
    s.apply_record(&rec(&[4, 80])).unwrap();
    assert!(s.aux.message.is_some());
    s.apply_record(&rec(&[4, 64])).unwrap();
    assert!(s.aux.message.is_none());
}

/// Flat saved regions cross rows; last-row starts clamp both writes and restore to the same position.
#[test]
fn saved_nonempty_message_regions_and_control_lifetimes() {
    let rows: Value =
        serde_json::from_str(include_str!("../../tests/data/display-message-region.json")).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 10);
    for row in rows.as_array().unwrap() {
        let mut s = state();
        s.config.alternate = ScreenSize::Size27x132;
        s.apply_record(&rec(&[4, 64])).unwrap();
        let before = plane(&row["before"], "HostPlane");
        for (cell, &host) in s.frame.cells.iter_mut().zip(&before) {
            cell.host = host as u8;
        }
        s.frame.controls.cursor = 82;
        s.frame.controls.home = 82;
        s.frame.controls.message_row = row["row"].as_u64().unwrap() as usize;
        let col = row["startCol"].as_u64().unwrap() as u8;
        let a = s
            .apply_record(&rec(&[4, 34, col, col + 3, 240, 240, 240, 241]))
            .unwrap();
        assert!(matches!(&a.effects[..], [Effect::ErrorMessage(true)]));
        let m = &row["message"];
        assert_eq!(
            s.aux.message.as_ref().unwrap().position,
            m["messagePosition"].as_u64().unwrap() as usize
        );
        assert_eq!(s.frame.controls.home, 82);
        for (i, (cell, expected)) in s.frame.cells.iter().zip(plane(m, "HostPlane")).enumerate() {
            assert_eq!(
                u16::from(cell.host),
                expected,
                "message row{} col{} cmd{} at{i}",
                row["row"],
                row["startCol"],
                row["afterCommand"]
            );
        }
        let command = row["afterCommand"].as_u64().unwrap();
        match command {
            0 => (),
            1 => {
                s.apply_record(&rec(&[4, 80])).unwrap();
                assert!(s.aux.message.is_some());
            }
            2 => {
                s.apply_record(&rec(&[4, 64])).unwrap();
                assert!(s.aux.message.is_none());
                continue;
            }
            3 => {
                s.apply_record(&rec(&[4, 32, 0])).unwrap();
                assert!(s.aux.message.is_none());
                continue;
            }
            4 => {
                assert!(matches!(
                    s.apply_record(&rec(&[4, 33, 240, 240, 240, 242])),
                    Err(DisplayError::UnsupportedFeature(
                        UnsupportedFeature::NestedMessage
                    ))
                ));
            }
            _ => unreachable!(),
        };
        s.acknowledge_message().unwrap();
        let expected = if command == 4 {
            before
        } else {
            plane(&row["afterAck"], "HostPlane")
        };
        for (i, (cell, expected)) in s.frame.cells.iter().zip(expected).enumerate() {
            assert_eq!(
                u16::from(cell.host),
                expected,
                "ack row{} col{} cmd{command} at{i}",
                row["row"],
                row["startCol"]
            );
        }
        assert_eq!(s.frame.controls.home, 82);
    }
}

/// ROLL moves exact physical rows but leaves vacated rows, fields, cursor and SBA where they were.
#[test]
fn roll_both_directions_and_full_clear_have_native_geometry() {
    for down in [false, true] {
        let mut s = state();
        s.apply_record(&rec(&[4, 17, 0, 0, 193, 17, 2, 1, 194, 17, 3, 1, 195]))
            .unwrap();
        let cursor = s.frame.controls.cursor;
        let sba = s.frame.controls.write_address;
        s.apply_record(&rec(&[4, 35, if down { 129 } else { 1 }, 1, 3]))
            .unwrap();
        assert_eq!(
            [
                s.frame.cells[0].host,
                s.frame.cells[80].host,
                s.frame.cells[160].host
            ],
            if down {
                [193, 193, 194]
            } else {
                [194, 195, 195]
            }
        );
        assert_eq!(
            (s.frame.controls.cursor, s.frame.controls.write_address),
            (cursor, sba)
        );
        for operands in [[2, 1, 2], [1, 0, 2], [1, 2, 2], [1, 1, 25]] {
            assert!(
                s.apply_record(&rec(&[4, 35, operands[0], operands[1], operands[2]]))
                    .is_err()
            );
        }
    }
    let mut s = state();
    s.config.alternate = ScreenSize::Size27x132;
    s.apply_record(&rec(&[4, 32, 0])).unwrap();
    assert_eq!(
        (s.frame.geometry.rows(), s.frame.geometry.cols()),
        (27, 132)
    );
    s.apply_record(&rec(&[4, 64])).unwrap();
    assert_eq!((s.frame.geometry.rows(), s.frame.geometry.cols()), (24, 80));
    assert_eq!(s.frame.controls.cursor, 1);
    assert_eq!(s.frame.controls.write_address, 1);
}

/// A suspended record's Work cap applies to subsequent ack work, while a fresh read-only query has its own cap.
#[test]
fn continuation_work_and_working_limits_preserve_the_waiting_state() {
    let bytes = rec(&[
        4, 33, 240, 240, 240, 241, 4, 17, 0, 0, 193, 4, 33, 240, 240, 240, 242, 4, 17, 0, 0, 194,
    ]);
    let mut s = state();
    s.limits.screen.max_work = 25000;
    assert_eq!(
        s.apply_record(&bytes).unwrap().progress,
        Progress::AwaitingMessageAck
    );
    let old = s.frame.cells.to_vec();
    assert!(s.screen(&s.limits.screen).is_ok());
    assert!(matches!(
        s.acknowledge_message(),
        Err(DisplayError::ContinuationFailed {
            cause: super::error::ContinuationFailure::Screen(
                crate::screen::error::ScreenError::Limit {
                    resource: crate::screen::error::ScreenResource::Work,
                    ..
                }
            )
        })
    ));
    assert!(s.frame.cells == old.into_boxed_slice());
    assert!(s.pending.is_some());
    let mut s = state();
    s.limits.max_working_bytes = super::frame::retained_bytes(&s.limits, 1920, 0).unwrap() * 3;
    assert_eq!(
        s.apply_record(&bytes).unwrap().progress,
        Progress::AwaitingMessageAck
    );
    let old = s.frame.cells.to_vec();
    assert!(matches!(
        s.acknowledge_message(),
        Err(DisplayError::ContinuationFailed {
            cause: super::error::ContinuationFailure::Limit {
                resource: D::WorkingBytes,
                ..
            }
        })
    ));
    assert!(s.frame.cells == old.into_boxed_slice());
    assert!(s.aux.message.is_some());
}

/// A read-immediate GDS prelude emits once before a message wait and never repeats on ack/resume.
#[test]
fn gds_prelude_is_not_replayed_and_output_privacy_is_shared() {
    let mut s = state();
    let record = build_record(
        6,
        &[4, 33, 240, 240, 240, 241, 4, 17, 0, 0, 193],
        RecordOptions::default(),
    )
    .unwrap();
    let a = s.apply_record(&record).unwrap();
    assert!(matches!(
        &a.effects[..],
        [Effect::SendRecord(_), Effect::ErrorMessage(true)]
    ));
    assert_eq!(a.progress, Progress::AwaitingMessageAck);
    let debug = format!("{s:?}{a:?}");
    assert!(!debug.contains("240"));
    assert!(!debug.contains("continuation tape"));
    let a = s.acknowledge_message().unwrap();
    assert!(matches!(&a.effects[..], [Effect::ErrorMessage(false)]));
    assert_eq!(s.frame.controls.read_imm, 6);
    let mut s = state();
    s.limits.max_effects = 0;
    let record = build_record(6, &[], RecordOptions::default()).unwrap();
    assert!(matches!(
        s.apply_record(&record),
        Err(DisplayError::Limit {
            resource: D::Effects,
            ..
        })
    ));
    assert_eq!(s.frame.controls.read_imm, 0);
}

/// An unlock request on an already-unlocked keyboard must not survive to undo a later WCC1 lock.
#[test]
fn already_unlocked_wcc2_does_not_leave_a_same_record_unlock() {
    for first_wcc2 in [0, 8] {
        let mut s = state();
        assert!(!s.frame.controls.keyboard_locked);
        let a = s
            .apply_record(&rec(&[4, 17, 0, first_wcc2, 4, 17, 32, 0]))
            .unwrap();
        assert!(a.status.locked);
        assert!(s.frame.controls.keyboard_locked);
        assert_eq!(s.frame.controls.pending_cc2 & 8, 0);
        assert!(!s.frame.controls.unlock_pending);
    }
}
/// A genuinely locked keyboard still accepts the same WCC2 unlock bit at the record footer.
#[test]
fn locked_keyboard_wcc2_unlock_is_preserved() {
    let mut s = state();
    s.apply_record(&rec(&[4, 64])).unwrap();
    assert!(s.frame.controls.keyboard_locked);
    let a = s.apply_record(&rec(&[4, 17, 0, 8])).unwrap();
    assert!(!a.status.locked);
    assert!(!s.frame.controls.keyboard_locked);
    assert_eq!(s.frame.controls.pending_cc2 & 8, 8);
    assert!(!s.frame.controls.unlock_pending);
}
