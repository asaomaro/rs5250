//! Sysreq contracts use owned synthetic native records and numeric observations; no vendor save reader or raw public getter is involved.
use super::super::{
    DisplayConfig, DisplayState,
    apply::Progress,
    effects::Effect,
    error::{DisplayError, DisplayResource},
    limits::DisplayLimits,
    transaction::HostFormat,
};
use super::*;
use crate::{
    protocol::gds::{self, RecordOptions},
    screen::limits::ScreenLimits,
    terminal_type::ScreenSize,
};
use serde_json::Value;

/// Logical records are the real public receive boundary; no listener/socket or external runtime is necessary.
fn record(body: &[u8]) -> Vec<u8> {
    gds::build_record(2, body, RecordOptions::default()).unwrap()
}
/// The canonical source setup retains two input fields while the PS overlay later owns only one.
fn state(alt: bool, locked: bool) -> DisplayState {
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size27x132,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    s.apply_record(&record(if alt { &[4, 32, 0] } else { &[4, 64] }))
        .unwrap();
    s.apply_record(&record(&[
        4, 17, 0, 8, 1, 1, 16, 17, 1, 2, 29, 64, 0, 32, 0, 4, 193, 194, 0, 0, 17, 1, 12, 29, 64, 0,
        32, 0, 3, 195, 0, 0, 19, 1, 4, 4, 66, 0, 0,
    ]))
    .unwrap();
    s.input(InputAction::Key(InputKey::ToggleInsert)).unwrap();
    s.frame.controls.keyboard_locked = locked;
    s.frame.controls.vertical_hint = Some(83);
    s
}
/// Actual replies are compared as logical GDS; source fixture EOR belongs only to the transport capture.
fn replies(effects: &[Effect]) -> Vec<Vec<u8>> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::SendRecord(b) => Some(b.as_slice().to_vec()),
            _ => None,
        })
        .collect()
}
/// Tests never feed source-owned serialized saves to the native decoder.
fn save(s: &mut DisplayState) -> Vec<u8> {
    let a = s.apply_record(&record(&[4, 2])).unwrap();
    let r = replies(&a.effects);
    gds::parse_record(&r[0]).unwrap().data.to_vec()
}
/// Only fixed structural/runtime metadata and synthetic host samples are compared; source plane flag encodings are not a native API.
fn metadata(s: &DisplayState, value: &Value, case: &Value, phase: &str) {
    macro_rules! same {
        ($actual:expr,$expected:expr) => {
            assert_eq!(
                $actual,
                $expected,
                "geometry={} locked={} route={} scenario={:?} finish={:?} phase={phase}",
                case["geometry"],
                case["locked"],
                case["route"],
                case.get("scenario"),
                case.get("finish")
            )
        };
    }

    let b = &value["base"];
    same!(
        s.frame.geometry.rows(),
        value["rows"].as_u64().unwrap() as usize
    );
    same!(
        s.frame.geometry.cols(),
        value["cols"].as_u64().unwrap() as usize
    );
    same!(
        s.input_status().sysreq,
        value["sysreq_mode"].as_bool().unwrap()
    );
    same!(
        s.input_status().cursor,
        b["cursor"].as_u64().unwrap() as usize
    );
    same!(s.input_status().locked, b["locked"].as_bool().unwrap());
    same!(
        s.frame.controls.insert_mode,
        value["insertMode"].as_bool().unwrap()
    );
    same!(
        s.frame.controls.home,
        value["homePos"].as_u64().unwrap() as usize
    );
    same!(
        s.frame.controls.pending_read,
        b["pending_read"].as_u64().unwrap() as u8
    );
    same!(
        s.frame.controls.pending_aid,
        b["pending_aid"].as_u64().unwrap() as u8
    );
    same!(
        s.frame.controls.error_mode,
        b["error_mode"].as_bool().unwrap()
    );
    same!(
        s.frame.controls.error_help,
        b["error_help_mode"].as_bool().unwrap()
    );
    same!(
        s.frame.controls.master_mdt,
        b["masterMDT"].as_bool().unwrap()
    );
    same!(
        s.frame.controls.error_during_sysreq.is_some(),
        value["error_during_sysreq_mode"].as_bool().unwrap()
    );
    same!(
        matches!(s.aux.host, HostFormat::Current),
        value["ds_ps_same_fft"].as_bool().unwrap()
    );
    let fields = b["fields"].as_array().unwrap();
    same!(s.frame.fields.len(), fields.len());
    for (f, v) in s.frame.fields.iter().zip(fields) {
        same!(f.spec.start, v[0].as_u64().unwrap() as usize);
        same!(f.spec.ffw.raw(), v[2].as_u64().unwrap() as u16);
        same!(f.exit_ready, v[3].as_bool().unwrap());
    }
}
/// The native saved format differs deliberately; only non-save source replies are byte parity targets.
fn source_replies(value: &Value) -> Vec<Vec<u8>> {
    value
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
        .collect()
}

/// Public Sysreq follows two independently measured contention routes, and the incoming WTD is not replayed before response.
#[test]
fn two_contention_routes_accept_input_then_resume_one_tape() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-sysreq-contention.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 2);
    for row in rows.as_array().unwrap() {
        let mut s = state(false, false);
        s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        let blocked = s.apply_record(&record(&[4, 17, 0, 8, 194])).unwrap();
        assert_eq!(blocked.progress, Progress::AwaitingSystemRequestResponse);
        assert!(blocked.status.sysreq);
        assert_ne!(s.frame.cells[0].host, 194);
        let typed = s.input(InputAction::Character('X')).unwrap();
        assert_eq!(
            typed.applied.progress,
            Progress::AwaitingSystemRequestResponse
        );
        assert!(s.pending.is_some());
        assert!(typed.applied.effects.is_empty());
        let entered = s.input(InputAction::Aid(AidKey::Enter)).unwrap();
        assert_eq!(entered.applied.progress, Progress::Complete);
        assert!(!entered.applied.status.sysreq);
        assert!(s.pending.is_none());
        assert_eq!(
            s.frame.cells[0].host,
            row["after"]["HostPlane"][0].as_u64().unwrap() as u8
        );
        assert_eq!(
            replies(&entered.applied.effects),
            source_replies(&row["sent"])
        );
    }
}
/// All lifecycle rows retain their entry-route conditions; opaque source save bytes are never treated as a native format.
#[test]
fn measured_sysreq_lifecycles_keep_ps_ds_and_runtime_subsets() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-sysreq-lifecycle.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 152);
    for row in rows.as_array().unwrap() {
        let scenario = row["scenario"].as_u64().unwrap();
        let mut s = state(row["geometry"] == 1, row["locked"] == 1);
        let saved = if scenario == 14 {
            let insert = s.frame.controls.insert_mode;
            let locked = s.frame.controls.keyboard_locked;
            s.frame.controls.insert_mode = false;
            s.frame.controls.keyboard_locked = false;
            let p = save(&mut s);
            s.frame.controls.insert_mode = insert;
            s.frame.controls.keyboard_locked = locked;
            Some(p)
        } else {
            None
        };
        s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        metadata(&s, &row["overlay"], row, "overlay");
        if scenario != 15 {
            s.input(InputAction::Character('X')).unwrap();
        }
        if scenario == 16 {
            s.frame.controls.cursor += 1;
            s.input(InputAction::Character('Y')).unwrap();
        }
        let mut sent = Vec::new();
        match scenario {
            0 => {
                let a = s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
                sent = replies(&a.applied.effects);
            }
            1 => {
                let a = s.input(InputAction::Key(InputKey::Reset)).unwrap();
                sent = replies(&a.applied.effects);
            }
            2 | 15 | 16 => {
                let a = s.input(InputAction::Aid(AidKey::Enter)).unwrap();
                sent = replies(&a.applied.effects);
            }
            3..=6 => {
                let key = match scenario {
                    3 => AidKey::F1,
                    4 => AidKey::Attn,
                    5 => AidKey::TestRequest,
                    _ => AidKey::Help,
                };
                let a = s.input(InputAction::Aid(key)).unwrap();
                sent = replies(&a.applied.effects);
            }
            7..=12 => {
                let body: &[u8] = match scenario {
                    7 => &[4, 64],
                    8 => &[4, 32, 0],
                    9 => &[4, 33, 240, 240, 240, 241],
                    10 => &[4, 80],
                    11 => &[4, 82, 0, 0],
                    _ => &[4, 114],
                };
                let a = s.apply_record(&record(body)).unwrap();
                sent = replies(&a.effects);
            }
            13 => {
                let a = s.apply_record(&record(&[4, 2])).unwrap();
                assert_eq!(
                    replies(&a.effects).len(),
                    row["save_records"].as_u64().unwrap() as usize
                );
            }
            14 => {
                s.apply_record(&record(saved.as_ref().unwrap())).unwrap();
            }
            17 => {
                s.frame.controls.cursor = 0;
                let a = s.input(InputAction::Character('A')).unwrap();
                assert_eq!(
                    a.outcome,
                    InputOutcome::Rejected(InputRejection::Operator(5))
                );
                sent = replies(&a.applied.effects);
            }
            18 => {
                s.apply_record(&record(&[4, 33, 240, 240, 240, 241]))
                    .unwrap();
                let a = s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
                sent = replies(&a.applied.effects);
            }
            _ => unreachable!(),
        }
        if !row["exception"].is_null() {
            // These four measured CUALT failures expose partially modified source state, not a successful native target (D48).
            assert_eq!(scenario, 8);
            assert_eq!(row["geometry"], 0);
            assert!(!s.input_status().sysreq);
            assert_eq!(s.frame.geometry.rows(), 27);
            assert_eq!(s.input_status().cursor, 1);
            continue;
        }
        metadata(&s, &row["after"], row, "after");
        if scenario != 13 {
            assert_eq!(sent, source_replies(&row["sent"]), "scenario={scenario}");
        }
        if row["post_reset"].is_object() {
            s.input(InputAction::Key(InputKey::Reset)).unwrap();
            metadata(&s, &row["post_reset"], row, "post_reset");
        }
        if row["post_host_wec"].is_object() {
            s.apply_record(&record(&[4, 33, 240, 240, 240, 241]))
                .unwrap();
            metadata(&s, &row["post_host_wec"], row, "post_host_wec");
        }
    }
}
/// Pointer identity, not metadata equality, determines whether CF clears PS or only the detached DS table.
#[test]
fn all_twenty_four_detached_read_and_cf_targets_use_current_physical() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-sysreq-detached.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 24);
    for row in rows.as_array().unwrap() {
        let mut s = state(row["geometry"] == 1, false);
        s.frame.controls.insert_mode = false;
        let saved = save(&mut s);
        s.apply_record(&record(&[
            4, 80, 4, 17, 0, 8, 1, 1, 16, 17, 1, 2, 0, 0, 0, 0, 17, 1, 12, 0, 0, 0, 17, 1, 22, 29,
            64, 0, 32, 0, 3, 196, 197, 198, 19, 1, 23, 4, 66, 0, 0,
        ]))
        .unwrap();
        s.input(InputAction::Key(InputKey::ToggleInsert)).unwrap();
        s.frame.controls.keyboard_locked = row["locked"] == 1;
        s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        s.input(InputAction::Character('X')).unwrap();
        s.apply_record(&record(&saved)).unwrap();
        metadata(&s, &row["restored"], row, "restored");
        let action = match row["finish"].as_u64().unwrap() {
            0 => InputAction::Key(InputKey::Reset),
            1 => InputAction::Aid(AidKey::Enter),
            _ => InputAction::Aid(AidKey::F1),
        };
        let a = s.input(action).unwrap();
        metadata(&s, &row["after_finish"], row, "after_finish");
        assert_eq!(
            replies(&a.applied.effects),
            source_replies(&row["finish_sent"])
        );
        let a = s.apply_record(&record(&[4, 114])).unwrap();
        assert_eq!(replies(&a.effects), source_replies(&row["read_sent"]));
        metadata(&s, &row["after_read"], row, "after_read");
        s.apply_record(&record(&[4, 80])).unwrap();
        metadata(&s, &row["after_cf"], row, "after_cf");
        s.apply_record(&record(&[4, 33, 240, 240, 240, 241]))
            .unwrap();
        metadata(&s, &row["after_wec"], row, "after_wec");
    }
}
/// Opening at first, middle and last message rows keeps the global default independent of the two ordinary attribute markers.
#[test]
fn twenty_four_boundary_observations_include_the_last_column_terminator() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-sysreq-boundary.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 24);
    for row in rows.as_array().unwrap() {
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: row["ccsid"].as_u64().unwrap() as u32,
                alternate: ScreenSize::Size27x132,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        s.apply_record(&record(if row["geometry"] == 1 {
            &[4, 32, 0]
        } else {
            &[4, 64]
        }))
        .unwrap();
        let body: Vec<u8> = row["initial_body"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        s.apply_record(&record(&body)).unwrap();
        let default = s.frame.row1_default;
        s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        let base = (row["row"].as_u64().unwrap() as usize - 1) * s.frame.geometry.cols();
        for (i, p) in row["positions"].as_array().unwrap().iter().enumerate() {
            let at = base + p.as_u64().unwrap() as usize;
            assert_eq!(
                s.frame.cells[at].host,
                row["overlay"]["HostPlane"][i].as_u64().unwrap() as u8
            );
        }
        assert_eq!(s.frame.row1_default, default);
        assert_eq!(s.frame.fields.len(), 1);
        assert_eq!(s.frame.fields[0].spec.start, base + 1);
    }
}
/// Native restoration keeps complete BMP/Four roles rather than reproducing the measured source save's Unicode-plane loss.
#[test]
fn twelve_roundtrip_cases_preserve_complete_native_unicode_roles() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-sysreq-roundtrip.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 12);
    for row in rows.as_array().unwrap() {
        let cp = row["ccsid"].as_u64().unwrap() as u32;
        let ch = char::from_u32(row["scalar"].as_u64().unwrap() as u32).unwrap();
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: cp,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        s.apply_record(&record(&[4, 64, 4, 17, 0, 8, 19, 1, 3, 4, 66, 0, 0]))
            .unwrap();
        let mut units = [0; 2];
        let units = ch.encode_utf16(&mut units);
        let mut body = vec![
            4,
            17,
            0,
            8,
            17,
            24,
            2,
            21,
            0,
            (8 + units.len() * 2) as u8,
            217,
            84,
            64,
            0,
            4,
            176,
        ];
        for unit in units {
            body.extend(unit.to_be_bytes());
        }
        s.apply_record(&record(&body)).unwrap();
        let base = 1841;
        let original: Vec<_> = s.frame.cells[base..base + 4].to_vec();
        s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        s.input(InputAction::Character('X')).unwrap();
        let a = s.input(InputAction::Aid(AidKey::Enter)).unwrap();
        assert!(!a.applied.status.sysreq);
        for (old, new) in original.iter().zip(&s.frame.cells[base..base + 4]) {
            assert!(
                old.host == new.host
                    && old.translated == new.translated
                    && old.dbcs == new.dbcs
                    && old.unicode == new.unicode
            );
        }
        assert!(if ch.len_utf16() == 2 {
            edit::four(&s.frame, base)
        } else {
            edit::pair(&s.frame, base)
        });
    }
}
/// Current geometry is authoritative while global fields may legitimately remain in visited inactive storage.
#[test]
fn geometry_restoration_keeps_inactive_information_and_rejects_source_growth_exception() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-sysreq-geometry.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 8);
    for row in rows.as_array().unwrap() {
        let origin = row["origin"] == 1;
        let network = row["network"] == 1;
        let mut s = state(network, false);
        s.frame.controls.insert_mode = false;
        s.apply_record(&record(&[
            4, 80, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 32, 0, 3, 193, 194, 195, 19, 1, 3,
        ]))
        .unwrap();
        let saved = save(&mut s);
        s.apply_record(&record(if origin { &[4, 32, 0] } else { &[4, 64] }))
            .unwrap();
        let last = s.frame.geometry.rows() as u8;
        s.apply_record(&record(&[
            4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 32, 0, 3, 196, 197, 198, 17, last, 1, 29, 64, 0, 32,
            0, 3, 199, 200, 201, 19, 1, 3,
        ]))
        .unwrap();
        let tail = (s.frame.geometry.rows() - 1) * s.frame.geometry.cols() + 1;
        s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        s.input(InputAction::Character('X')).unwrap();
        s.apply_record(&record(&saved)).unwrap();
        let before = s.input_status();
        let result = s.input(InputAction::Key(InputKey::Reset));
        if !origin && network {
            assert!(matches!(result, Err(DisplayError::InvalidAddress { .. })));
            assert_eq!(s.input_status(), before);
            assert!(s.aux.sysreq.is_some());
            s.apply_record(&record(&[4, 64])).unwrap();
            assert!(!s.input_status().sysreq);
            continue;
        }
        result.unwrap();
        assert_eq!(s.frame.geometry.rows(), if network { 27 } else { 24 });
        assert_eq!(s.frame.physical(tail).unwrap().host, 199);
        assert!(s.frame.fields.iter().any(|f| f.spec.start == tail));
        let screen = s.screen(&ScreenLimits::default()).unwrap();
        assert!(
            screen
                .fields()
                .iter()
                .all(|f| f.start + f.len <= s.frame.geometry.len())
        );
        if origin && !network {
            let native = save(&mut s);
            s.apply_record(&record(&native)).unwrap();
            assert_eq!(s.frame.physical(tail).unwrap().host, 199);
            let mut fresh = state(false, false);
            let before = fresh.input_status();
            assert!(matches!(
                fresh.apply_record(&record(&native)),
                Err(DisplayError::InvalidSavedPayload)
            ));
            assert_eq!(fresh.input_status(), before);
        }
    }
}
/// New visits after opening are not silently discarded when only the original prefix belongs to the snapshot.
#[test]
fn restoring_a_smaller_snapshot_preserves_new_tail_on_clear_recovery() {
    let mut s = state(false, false);
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    let mut other = state(true, false);
    other
        .apply_record(&record(&[4, 17, 0, 8, 17, 20, 10, 193]))
        .unwrap();
    let native = save(&mut other);
    s.apply_record(&record(&native)).unwrap();
    let at = (20 - 1) * 132 + 9;
    assert_eq!(s.frame.physical(at).unwrap().host, 193);
    s.apply_record(&record(&[4, 64])).unwrap();
    assert!(!s.input_status().sysreq);
    assert_eq!(s.frame.physical(at).unwrap().host, 193);
}
/// A normal-size snapshot can already own a visited alternate tail; later network restores cannot erase that saved information.
#[test]
fn normal_snapshot_restores_its_previously_visited_inactive_prefix() {
    let mut s = state(true, false);
    let at = 19 * 132 + 9;
    s.apply_record(&record(&[4, 17, 0, 8, 17, 20, 10, 193]))
        .unwrap();
    s.apply_record(&record(&[4, 64])).unwrap();
    assert_eq!(s.frame.physical(at).unwrap().host, 193);
    s.apply_record(&record(&[4, 17, 0, 8])).unwrap();
    let normal = save(&mut s);
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    let mut other = state(true, false);
    other
        .apply_record(&record(&[4, 17, 0, 8, 17, 20, 10, 194]))
        .unwrap();
    let alternate = save(&mut other);
    s.apply_record(&record(&alternate)).unwrap();
    s.apply_record(&record(&normal)).unwrap();
    assert_eq!(s.frame.physical(at).unwrap().host, 194);
    s.input(InputAction::Key(InputKey::Reset)).unwrap();
    assert_eq!(s.frame.geometry.rows(), 24);
    assert_eq!(s.frame.physical(at).unwrap().host, 193);
    assert!(!s.input_status().sysreq);
}
/// WCC consumers must visit the same actual physical owner as fields restored outside the active geometry.
#[test]
fn wcc_groups_reset_and_erase_retained_inactive_fields_without_panicking() {
    let source: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-inactive-wcc.json"
    ))
    .unwrap();
    assert_eq!(source.as_array().unwrap().len(), 14);
    for modified in [false, true] {
        for group in 0..8u8 {
            let mut s = state(false, false);
            let normal = save(&mut s);
            s.apply_record(&record(&[4, 32, 0])).unwrap();
            let ffw = if modified { 72 } else { 64 };
            s.apply_record(&record(&[
                4, 17, 0, 8, 17, 1, 2, 29, ffw, 0, 32, 0, 3, 196, 197, 198, 17, 27, 1, 29, ffw, 0,
                32, 0, 3, 199, 200, 201, 19, 1, 3,
            ]))
            .unwrap();
            let tail = 26 * 132 + 1;
            s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
            s.input(InputAction::Character('X')).unwrap();
            s.apply_record(&record(&normal)).unwrap();
            s.input(InputAction::Key(InputKey::Reset)).unwrap();
            assert_eq!(s.frame.geometry.rows(), 24);
            assert_eq!(s.frame.physical(tail).unwrap().host, 199);
            s.apply_record(&record(&[4, 17, group << 5, 0])).unwrap();
            let erased = group >= 4 && (modified || matches!(group, 5 | 7));
            let reset = matches!(group, 2 | 3 | 5 | 6 | 7);
            let field = s
                .frame
                .fields
                .iter()
                .find(|f| f.spec.start == tail)
                .unwrap();
            assert_eq!(
                s.frame.physical(tail).unwrap().host,
                if erased { 0 } else { 199 },
                "group={group} modified={modified}"
            );
            assert_eq!(field.spec.ffw.modified(), !reset && (modified || erased));
            assert_eq!(
                s.frame.physical(tail - 1).unwrap().input_mdt,
                !reset && (modified || erased)
            );
            if !modified && group != 0 {
                for observed in source
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|v| v["wcc"] == u64::from(group << 5))
                {
                    assert_eq!(observed["rows"], 24);
                    assert_eq!(observed["physical"], 3564);
                    assert!(observed["before_reset_exception"].is_null());
                    // F111/D48: Source lost G to X before WCC; compare erasure and metadata while native keeps the saved G.
                    assert_eq!(observed["after_tail"] == 0, erased);
                    assert_eq!(
                        observed["after_wcc"]["base"]["fields"][1][2]
                            .as_u64()
                            .unwrap(),
                        u64::from(field.spec.ffw.raw())
                    );
                }
            }
            if reset {
                assert!(!s.frame.controls.master_mdt);
            }
            assert!(
                s.screen(&ScreenLimits::default())
                    .unwrap()
                    .fields()
                    .iter()
                    .all(|f| f.start + f.len <= 1920)
            );
        }
    }
}
/// All publication paths share snapshot/overlay/detached declaration masks and the public whole-glyph closure.
#[test]
fn snapshot_and_detached_formats_mask_values_without_a_public_raw_escape() {
    let mut s = state(false, false);
    s.apply_record(&record(&[
        4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 39, 0, 4, 226, 197, 195, 217,
    ]))
    .unwrap();
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    for c in &mut s.frame.cells[1..7] {
        c.attribute = crate::screen::attributes::DisplayAttribute::default();
        c.marker = None;
    }
    let text = s
        .screen(&ScreenLimits::default())
        .unwrap()
        .text(&ScreenLimits::default())
        .unwrap();
    assert!(!text.contains("SECR"));
    assert!(!format!("{s:?}").contains("SECR"));
    s.input(InputAction::Key(InputKey::Reset)).unwrap();
    let hidden = save(&mut s);
    s.apply_record(&record(&[
        4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 32, 0, 4, 226, 197, 195, 217, 19, 1, 3,
    ]))
    .unwrap();
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    s.apply_record(&record(&hidden)).unwrap();
    s.input(InputAction::Key(InputKey::Reset)).unwrap();
    assert!(matches!(s.aux.host, HostFormat::Detached(_)));
    let a = s
        .screen(&ScreenLimits::default())
        .unwrap()
        .snapshot(&ScreenLimits::default())
        .unwrap();
    assert!(
        a.cells()
            .iter()
            .skip(2)
            .take(4)
            .all(|c| matches!(c.content, crate::screen::model::PublicContent::Blank))
    );
    s.apply_record(&record(&[4, 80])).unwrap();
    assert!(s.aux.host_fields(&s.frame).unwrap().is_empty());
}
/// Enter consumes exactly the current first field's requested Host extent and never invents bytes beyond its declaration.
#[test]
fn sysreq_enter_preserves_null_rules_and_rejects_maxreturn_overread() {
    let mut s = state(false, false);
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    s.input(InputAction::Character('X')).unwrap();
    s.frame.controls.cursor += 1;
    s.input(InputAction::Character('Y')).unwrap();
    let a = s.input(InputAction::Aid(AidKey::Enter)).unwrap();
    let bytes = replies(&a.applied.effects);
    assert_eq!(
        gds::parse_record(&bytes[0]).unwrap().data,
        [0xe7, 0x40, 0xe8]
    );
    assert_eq!(gds::parse_record(&bytes[0]).unwrap().raw_flag1, 4);
    let mut s = state(false, false);
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    s.frame.fields[0].spec.max_return_bytes = Some(79);
    let before = s.input_status();
    assert!(matches!(
        s.input(InputAction::Aid(AidKey::Enter)),
        Err(DisplayError::ReplyCapacity)
    ));
    assert_eq!(s.input_status(), before);
    assert!(s.aux.sysreq.is_some());
    let mut zero = state(false, false);
    zero.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    zero.input(InputAction::Character('X')).unwrap();
    zero.frame.fields[0].spec.max_return_bytes = Some(0);
    let a = zero.input(InputAction::Aid(AidKey::Enter)).unwrap();
    let bytes = replies(&a.applied.effects);
    assert_eq!(gds::parse_record(&bytes[0]).unwrap().data, [0xe7]);
}
/// Any failure after entering a continuation path preserves both the edited prefix and the original ledger/tape position.
#[test]
fn sysreq_continuation_limits_never_reset_or_partially_resume() {
    let mut s = state(false, false);
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    s.limits.max_commands = 2;
    s.apply_record(&record(&[4, 17, 0, 8, 193])).unwrap();
    s.input(InputAction::Character('X')).unwrap();
    let before = s.input_status();
    let host = s.frame.cells[0].host;
    for ch in ['Y', 'Z'] {
        assert!(matches!(
            s.input(InputAction::Character(ch)),
            Err(DisplayError::ContinuationFailed {
                cause: super::super::error::ContinuationFailure::Limit {
                    resource: DisplayResource::Commands,
                    limit: 2
                }
            })
        ));
        assert_eq!(s.input_status(), before);
        assert_eq!(s.frame.cells[0].host, host);
        assert!(s.pending.is_some());
    }
    let mut s = state(false, false);
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    s.input(InputAction::Character('X')).unwrap();
    s.limits.max_reply_bytes = 10;
    let before = s.input_status();
    assert!(s.input(InputAction::Aid(AidKey::Enter)).is_err());
    assert_eq!(s.input_status(), before);
    assert!(s.aux.sysreq.is_some());
    let mut s = state(false, false);
    let owned = s.owned_bytes().unwrap();
    let snapshot = s.frame.arrays_bytes(&s.limits).unwrap();
    s.limits.max_retained_bytes = owned + snapshot - 1;
    let before = s.input_status();
    assert!(s.input(InputAction::Aid(AidKey::SysReq)).is_err());
    assert_eq!(s.input_status(), before);
    assert!(s.aux.sysreq.is_none());
}
/// Normal alternate-row input must fit the product defaults; this deliberately exposes any insufficient cumulative default budget.
#[test]
fn default_limits_allow_all_130_alternate_sysreq_characters_before_enter() {
    full_alternate_input(false);
}
/// A separately configured high bound verifies semantics independently of the default-size decision, without refunding any cumulative reservation.
#[test]
fn explicit_working_budget_allows_the_same_130_character_continuation() {
    full_alternate_input(true);
}
/// An explicit old-size budget still rejects atomically, including the retained continuation's counters.
#[test]
fn small_working_limit_preserves_accepted_sysreq_prefix_and_pending_budget() {
    let mut s = full_input_state(false, false);
    s.limits.max_working_bytes = 4 * 1024 * 1024;
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    s.apply_record(&record(&[4, 17, 0, 8, 194])).unwrap();
    let mut accepted = 0;
    loop {
        let status = s.input_status();
        let cells = s.frame.cells.clone();
        let usage = s.pending.as_ref().unwrap().usage();
        match s.input(InputAction::Character('A')) {
            Ok(_) => {
                accepted += 1;
                assert!(accepted < 130);
            }
            Err(DisplayError::ContinuationFailed {
                cause:
                    super::super::error::ContinuationFailure::Limit {
                        resource: DisplayResource::WorkingBytes,
                        limit: 4194304,
                    },
            }) => {
                assert!(accepted > 0);
                assert_eq!(s.input_status(), status);
                assert!(s.frame.cells == cells);
                assert_eq!(s.pending.as_ref().unwrap().usage(), usage);
                assert!(s.aux.sysreq.is_some());
                break;
            }
            result => panic!("unexpected result: {result:?}"),
        }
    }
}
/// Invalid typed shape and per-call limits do not invalidate a healthy suspended host record.
#[test]
fn sysreq_preflight_errors_keep_their_classification_and_live_continuation() {
    let mut s = state(false, false);
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    s.apply_record(&record(&[4, 17, 0, 8, 194])).unwrap();
    let before = s.input_status();
    let usage = s.pending.as_ref().unwrap().usage();
    assert!(matches!(
        s.input(InputAction::MoveTo { row: 24, column: 0 }),
        Err(DisplayError::Screen(
            crate::screen::error::ScreenError::InvalidPosition
        ))
    ));
    s.limits.max_input_bytes = 0;
    assert!(matches!(
        s.input(InputAction::Character('A')),
        Err(DisplayError::Limit {
            resource: DisplayResource::InputBytes,
            limit: 0
        })
    ));
    s.limits.max_input_bytes = DisplayLimits::default().max_input_bytes;
    s.limits.max_commands = 0;
    assert!(matches!(
        s.input(InputAction::Key(InputKey::Right)),
        Err(DisplayError::Limit {
            resource: DisplayResource::Commands,
            limit: 0
        })
    ));
    s.limits.max_commands = DisplayLimits::default().max_commands;
    assert_eq!(s.input_status(), before);
    assert_eq!(s.pending.as_ref().unwrap().usage(), usage);
    s.input(InputAction::Character('X')).unwrap();
    assert_eq!(
        s.input(InputAction::Aid(AidKey::Enter))
            .unwrap()
            .applied
            .progress,
        Progress::Complete
    );
}
/// Standard full-row setup is overwrite by default, with one original field and the actual alternate geometry.
fn full_input_state(insert: bool, high: bool) -> DisplayState {
    let limits = DisplayLimits {
        max_working_bytes: if high {
            128 * 1024 * 1024
        } else {
            DisplayLimits::default().max_working_bytes
        },
        ..DisplayLimits::default()
    };
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size27x132,
        },
        limits,
    )
    .unwrap();
    s.apply_record(&record(&[
        4, 32, 0, 4, 17, 0, 8, 17, 1, 2, 29, 64, 0, 32, 0, 4, 193, 194, 0, 0, 19, 1, 3, 4, 66, 0, 0,
    ]))
    .unwrap();
    if insert {
        s.input(InputAction::Key(InputKey::ToggleInsert)).unwrap();
    }
    assert_eq!(s.input_status().insert, insert);
    s
}
/// One scalar per call exercises actual simultaneous clone/output costs throughout the same suspended record.
fn full_alternate_input(high: bool) {
    let mut s = full_input_state(false, high);
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    let a = s.apply_record(&record(&[4, 17, 0, 8, 194])).unwrap();
    assert_eq!(a.progress, Progress::AwaitingSystemRequestResponse);
    for position in 0..130 {
        let previous = s.pending.as_ref().unwrap().usage();
        let result = s.input(InputAction::Character('A'));
        assert!(
            result.is_ok(),
            "position={position} previous_working_work_input={previous:?} error={:?}",
            result.as_ref().err()
        );
        let applied = result.unwrap();
        assert_eq!(
            applied.applied.progress,
            Progress::AwaitingSystemRequestResponse,
            "position={position} outcome={:?}",
            applied.outcome
        );
    }
    if high {
        eprintln!(
            "sysreq130 pre_enter working_work_input={:?}",
            s.pending.as_ref().unwrap().usage()
        );
    }
    let a = s.input(InputAction::Aid(AidKey::Enter)).unwrap();
    assert_eq!(a.applied.progress, Progress::Complete);
    let bytes = replies(&a.applied.effects);
    assert_eq!(gds::parse_record(&bytes[0]).unwrap().data.len(), 130);
    assert!(!s.input_status().sysreq);
    assert!(s.pending.is_none());
}
/// Native save persists PS current format even when DS resolves a different table; all twelve observed owner/master targets are exact.
#[test]
fn twelve_save_owner_observations_restore_ps_format_not_host_read_format() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-sysreq-save-owner.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 12);
    for row in rows.as_array().unwrap() {
        let mode = row["mode"].as_u64().unwrap();
        let mut s = state(row["geometry"] == 1, false);
        if mode == 0 {
            s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
            s.input(InputAction::Character('X')).unwrap();
        }
        if mode == 1 {
            let original = save(&mut s);
            s.apply_record(&record(&[
                4, 80, 4, 17, 0, 8, 17, 1, 22, 29, 64, 0, 32, 0, 3, 196, 197, 198, 19, 1, 23,
            ]))
            .unwrap();
            s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
            s.apply_record(&record(&original)).unwrap();
            s.input(InputAction::Key(InputKey::Reset)).unwrap();
            assert!(matches!(s.aux.host, HostFormat::Detached(_)));
        }
        let fields: Vec<_> = s
            .frame
            .fields
            .iter()
            .map(|f| (f.spec.start, f.spec.len, f.spec.ffw.raw()))
            .collect();
        let saved_master = s.frame.controls.master_mdt;
        let native = save(&mut s);
        s.apply_record(&record(&[4, 64])).unwrap();
        s.apply_record(&record(&native)).unwrap();
        assert!(!s.input_status().sysreq);
        assert!(matches!(s.aux.host, HostFormat::Current));
        assert_eq!(
            s.frame
                .fields
                .iter()
                .map(|f| (f.spec.start, f.spec.len, f.spec.ffw.raw()))
                .collect::<Vec<_>>(),
            fields
        );
        let target = row["after_restore"]["base"]["fields"].as_array().unwrap();
        assert_eq!(s.frame.fields.len(), target.len());
        for (f, v) in s.frame.fields.iter().zip(target) {
            assert_eq!(f.spec.start, v[0].as_u64().unwrap() as usize);
        }
        assert_eq!(s.frame.controls.master_mdt, saved_master);
        assert_eq!(
            s.frame.controls.master_mdt,
            row["after_restore"]["base"]["masterMDT"].as_bool().unwrap()
        );
    }
}
/// A private restore never exports a saved caret outside the current geometry; the public transaction and snapshot remain intact on failure.
#[test]
fn inactive_saved_cursor_is_rejected_before_ps_restore_and_publication() {
    let mut s = state(true, false);
    s.input(InputAction::MoveTo { row: 26, column: 1 }).unwrap();
    assert_eq!(s.input_status().cursor, 3433);
    s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    let mut normal = state(false, false);
    let payload = save(&mut normal);
    s.apply_record(&record(&payload)).unwrap();
    let before = s.input_status();
    assert_eq!(s.frame.geometry.len(), 1920);
    assert!(s.aux.sysreq.is_some());
    let mut trial = super::super::transaction::Transaction::begin(&s, 0).unwrap();
    assert!(matches!(
        sysreq::restore(
            &mut trial.frame,
            &mut trial.aux,
            false,
            false,
            &s.limits,
            &mut trial.ledger,
            s.config.ccsid
        ),
        Err(DisplayError::InvalidAddress { .. })
    ));
    assert_eq!(trial.frame.controls.cursor, before.cursor);
    assert!(trial.aux.sysreq.is_some());
    assert!(matches!(
        s.input(InputAction::Key(InputKey::Reset)),
        Err(DisplayError::InvalidAddress { .. })
    ));
    assert_eq!(s.input_status(), before);
    assert!(s.aux.sysreq.is_some());
    s.apply_record(&record(&[4, 64])).unwrap();
    assert!(!s.input_status().sysreq);
    assert_eq!(s.input_status().cursor, 1);
}
/// Full-row Source observations distinguish overwrite completion from the final Insert refusal, without weakening either 130-step goal.
#[test]
fn four_full_input_cases_match_520_steps_and_one_final_reply_each() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-sysreq-full-input.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 4);
    let mut steps = 0;
    for row in rows.as_array().unwrap() {
        let insert = row["insert"] == 1;
        let mut s = full_input_state(insert, true);
        s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        let a = s.apply_record(&record(&[4, 17, 0, 8, 194])).unwrap();
        assert_eq!(a.progress, Progress::AwaitingSystemRequestResponse);
        let mut sent = Vec::new();
        for step in row["steps"].as_array().unwrap() {
            let position = step["position"].as_u64().unwrap();
            let a = s.input(InputAction::Character('A')).unwrap();
            assert_eq!(
                a.outcome,
                if insert && position == 129 {
                    InputOutcome::Rejected(InputRejection::Operator(18))
                } else {
                    InputOutcome::Accepted
                },
                "insert={insert} position={position}"
            );
            assert_eq!(
                a.applied.status.cursor,
                step["cursor"].as_u64().unwrap() as usize,
                "insert={insert} position={position}"
            );
            assert_eq!(a.applied.status.sysreq, step["sysreq"].as_bool().unwrap());
            assert_eq!(
                a.applied.status.awaiting_help,
                step["help"].as_bool().unwrap()
            );
            assert_eq!(
                a.applied.progress,
                if insert && position == 129 {
                    Progress::Complete
                } else {
                    Progress::AwaitingSystemRequestResponse
                }
            );
            sent.extend(replies(&a.applied.effects));
            steps += 1;
        }
        let a = s.input(InputAction::Aid(AidKey::Enter)).unwrap();
        if insert {
            assert_eq!(a.outcome, InputOutcome::Ignored(InputBlock::AwaitingHelp));
        } else {
            assert_eq!(a.outcome, InputOutcome::Accepted);
        }
        sent.extend(replies(&a.applied.effects));
        assert_eq!(sent, source_replies(&row["sent"]));
        assert!(s.pending.is_none());
        assert_eq!(s.frame.cells[0].host, 194);
    }
    assert_eq!(steps, 520);
}

/// Public resize/Sysreq/restore can retain a modified Unicode Only field outside active geometry.
#[test]
fn erase_input_visits_retained_unicode_fields_without_panicking() {
    for mode in [0, 32, 64, 128] {
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: 939,
                alternate: ScreenSize::Size27x132,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        s.apply_record(&record(&[4, 64, 4, 17, 0, 8])).unwrap();
        let normal = save(&mut s);
        s.apply_record(&record(&[4, 32, 0])).unwrap();
        s.apply_record(&record(&[
            4, 17, 0, 8, 17, 1, 2, 29, 72, 0, 32, 0, 3, 196, 197, 198, 17, 27, 1, 29, 72, 0, 130,
            mode, 144, 4, 145, 176, 32, 0, 8, 19, 1, 3,
        ]))
        .unwrap();
        let tail = 26 * 132 + 1;
        assert_eq!(
            s.input(InputAction::MoveTo {
                row: 26,
                column: if mode == 0 { 2 } else { 1 }
            })
            .unwrap()
            .outcome,
            InputOutcome::Accepted
        );
        assert_eq!(
            s.input(InputAction::Character('漢')).unwrap().outcome,
            InputOutcome::Accepted
        );
        let reserved = mode == 0 || mode == 64;
        let value_start = tail + usize::from(reserved);
        assert!(s.frame.physical(value_start).unwrap().host != 0);
        let first = s.frame.physical(tail).unwrap();
        let last = s.frame.physical(tail + 3).unwrap();
        s.input(InputAction::MoveTo { row: 0, column: 2 }).unwrap();
        s.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        s.input(InputAction::Character('X')).unwrap();
        s.apply_record(&record(&normal)).unwrap();
        s.input(InputAction::Key(InputKey::Reset)).unwrap();
        assert_eq!(s.frame.geometry.rows(), 24);
        let field = s
            .frame
            .fields
            .iter()
            .find(|f| f.spec.start == tail)
            .unwrap();
        assert!(field.spec.ffw.modified());
        assert!(field.spec.unicode.is_some());
        assert_eq!(
            field.spec.dbcs,
            match mode {
                0 => crate::screen::field::DbcsType::Only,
                32 => crate::screen::field::DbcsType::Pure,
                64 => crate::screen::field::DbcsType::Either,
                _ => crate::screen::field::DbcsType::Open,
            }
        );
        let applied = s.input(InputAction::Key(InputKey::EraseInput)).unwrap();
        assert_eq!(applied.outcome, InputOutcome::Accepted);
        if reserved {
            assert!(s.frame.physical(tail).unwrap() == first);
            assert!(s.frame.physical(tail + 3).unwrap() == last);
        }
        for at in value_start..value_start + 2 {
            let cell = s.frame.physical(at).unwrap();
            assert_eq!(cell.host, 0);
            assert!(cell.translated == super::super::frame::Translated::WireUnit(0));
            assert!(cell.unicode.is_none());
        }
        let field = s
            .frame
            .fields
            .iter()
            .find(|f| f.spec.start == tail)
            .unwrap();
        assert!(field.spec.ffw.modified() && s.frame.controls.master_mdt);
    }
}
