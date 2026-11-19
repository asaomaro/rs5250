//! Independent numeric reference data exercises actual current state, not a saved Node/public shape.
use super::{
    DisplayConfig, DisplayState,
    frame::{DbcsRole as D, Translated as T, UnicodeRole as U},
    limits::DisplayLimits,
};
use crate::{
    protocol::gds::{RecordOptions, build_record},
    terminal_type::ScreenSize,
};
use serde_json::Value;
/// Native canonical configuration has FullUnicode semantics without a compatibility option.
fn state(ccsid: u32) -> DisplayState {
    DisplayState::new(
        DisplayConfig {
            ccsid,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap()
}
/// Wire body arrays are already-independent inputs; this helper never derives expected values.
fn record(input: &Value) -> Vec<u8> {
    let body = if let Some(hex) = input.as_str() {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    } else {
        serde_json::from_value::<Vec<u8>>(input.clone()).unwrap()
    };
    build_record(2, &body, RecordOptions::default()).unwrap()
}
/// Expand only saved plane numeric records, preserving isolated units as numbers.
fn plane(row: &Value, key: &str) -> Vec<u32> {
    row[key]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| {
            std::iter::repeat_n(
                r[1].as_u64().unwrap() as u32,
                r[0].as_u64().unwrap() as usize,
            )
        })
        .collect()
}
/// Numeric diagnostics identify the first mismatch instead of dumping an entire host-like body.
fn compare(state: &DisplayState, row: &Value) {
    let host = plane(row, "HostPlane");
    let text = plane(row, "TextPlane");
    let dbcs = if row["DBCSPlane"].is_null() {
        vec![0; host.len()]
    } else {
        plane(row, "DBCSPlane")
    };
    let unicode = plane(row, "UnicodePlane");
    for (i, c) in state.frame.cells.iter().enumerate() {
        let current = match c.translated {
            T::Scalar(ch) => ch as u32,
            T::WireUnit(u) => u32::from(u),
        };
        assert_eq!(u32::from(c.host), host[i], "{} host{i}", row["id"]);
        assert_eq!(current, text[i], "{} text{i}", row["id"]);
        assert_eq!(
            match c.dbcs {
                D::None => 0,
                D::Broken | D::FieldOnly => 8,
                D::FieldPure => 9,
                D::ShiftIn | D::FieldEither => 16,
                D::FieldOpen => 24,
                D::ShiftOut => 32,
                D::Trail => 128,
                D::Lead => 192,
            },
            dbcs[i],
            "{} dbcs{i}",
            row["id"]
        );
        assert_eq!(
            match c.unicode {
                None => 0,
                Some(U::One) => 144,
                Some(U::Lead) => 145,
                Some(U::Trail) => 146,
                Some(U::EncodedByte) => 147,
            },
            unicode[i],
            "{} unicode{i}",
            row["id"]
        );
    }
    assert_eq!(
        state.frame.controls.write_address,
        row["sba"].as_u64().unwrap() as usize,
        "{} SBA",
        row["id"]
    );
}
/// Every captured partial overwrite is evaluated under the new canonical FullUnicode policy.
#[test]
fn partial_overwrites_keep_actual_translated_values_and_roles() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../tests/data/display-unicode-partial.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 171);
    for row in rows.as_array().unwrap() {
        let mut s = state(row["ccsid"].as_u64().unwrap() as u32);
        let result = s.apply_record(&record(&row["input"]));
        if row["sense_code"].as_u64().unwrap() != 0 || !row["exception"].is_null() {
            assert!(result.is_err(), "{}", row["id"]);
            continue;
        }
        result.unwrap_or_else(|e| panic!("{} {e}", row["id"]));
        compare(&s, row);
    }
}
/// Record boundaries retain translated/dirty semantics; replay is against the same private owner.
#[test]
fn two_record_sequences_do_not_reconstruct_old_text_from_host_bytes() {
    let rows: Value =
        serde_json::from_str(include_str!("../../tests/data/display-text-sequence.json")).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 30);
    for row in rows.as_array().unwrap() {
        let mut s = state(row["ccsid"].as_u64().unwrap() as u32);
        for body in row["record_bodies"].as_array().unwrap() {
            s.apply_record(&record(body))
                .unwrap_or_else(|e| panic!("{} {e}", row["id"]));
        }
        compare(&s, row);
    }
}
/// Every fallback and display-pair result is checked, including supplementary scalars and typed source exceptions.
#[test]
fn numeric_tables_match_all_units_and_pairs_for_five_canonical_pages() {
    for (filename, key, fallback) in [
        (
            include_str!("../../tests/data/display-unicode-fallback.json"),
            "fallbackRanges",
            true,
        ),
        (
            include_str!("../../tests/data/display-dbcs-mapping.json"),
            "ranges",
            false,
        ),
    ] {
        let rows: Value = serde_json::from_str(filename).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 5);
        for row in rows.as_array().unwrap() {
            let ccsid = row["ccsid"].as_u64().unwrap() as u32;
            let mut next = 0u32;
            for range in row[key].as_array().unwrap() {
                let start = range[0].as_u64().unwrap() as u32;
                let end = range[1].as_u64().unwrap() as u32;
                let expected = range[2].as_i64().unwrap();
                assert_eq!(start, next);
                for unit in start..=end {
                    if fallback {
                        assert_eq!(
                            u16::from_be_bytes(
                                super::text_tables::fallback(ccsid, unit as u16).unwrap()
                            ) as i64,
                            expected
                        );
                    } else if expected < 0 {
                        assert!(super::text_tables::dbcs(ccsid, unit as u16).is_err());
                    } else {
                        assert_eq!(
                            super::text_tables::dbcs(ccsid, unit as u16).unwrap() as i64,
                            expected
                        );
                    }
                }
                next = end + 1;
            }
            assert_eq!(next, 65536);
        }
    }
}

/// Unicode fields use translated-dependent input extents and keep their immutable declared display length.
#[test]
fn unicode_field_modes_share_current_lookup_and_display_metadata() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../tests/data/display-unicode-field-mode.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 45);
    for row in rows.as_array().unwrap() {
        let mut s = state(row["ccsid"].as_u64().unwrap() as u32);
        let applied = s
            .apply_record(&record(&row["input_hex"]))
            .unwrap_or_else(|e| panic!("{} {e}", row["id"]));
        compare(&s, row);
        let expected = &row["fields"].as_array().unwrap()[0];
        let f = &applied.screen.fields()[0];
        assert_eq!(f.len, 8);
        assert_eq!(f.start, expected[0].as_u64().unwrap() as usize);
        assert_eq!(
            f.start + f.input_len - 1,
            expected[1].as_u64().unwrap() as usize,
            "{} input end",
            row["id"]
        );
        let nls = plane(row, "NLSPlane");
        for (i, cell) in s.frame.cells.iter().enumerate() {
            assert_eq!(
                match cell.nls {
                    None => 0,
                    Some(super::frame::NlsMarker::Begin) => 129,
                    Some(super::frame::NlsMarker::End) => 128,
                },
                nls[i],
                "{} NLS{i}",
                row["id"]
            );
        }
    }
}

/// FullUnicode byte facts are distinct from older property-disabled observations; first07 preserves raw/DEL and mixed Euro preserves measured information loss.
#[test]
fn all_full_unicode_bytes_match_current_scalar_rules() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../tests/data/display-full-unicode-bytes.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 5);
    let mut exceptions = 0;
    for row in rows.as_array().unwrap() {
        let ccsid = row["ccsid"].as_u64().unwrap() as u32;
        assert_eq!(row["rows"].as_array().unwrap().len(), 256);
        for fact in row["rows"].as_array().unwrap() {
            let byte = fact[0].as_u64().unwrap() as u8;
            let mut s = state(ccsid);
            let body = serde_json::json!([4, 17, 0, 0, 16, 0, 1, byte]);
            s.apply_record(&record(&body)).unwrap();
            let cell = s.frame.cells[0];
            let text = match cell.translated {
                T::Scalar(ch) => ch as u32,
                T::WireUnit(u) => u32::from(u),
            };
            if byte == 7 {
                assert_eq!(cell.host, 7);
                assert_eq!(text, 127);
                assert_eq!(fact[1], 32);
                assert_eq!(fact[2], 32);
                exceptions += 1;
            } else if matches!(ccsid, 930 | 939) && byte == 0xe1 {
                // HOD discards Euro as space; retain the genuine scalar (hostserver-program child01 D5).
                assert_eq!(cell.host, 0xe1);
                assert_eq!(text, 0x20ac);
                assert_eq!(fact[2], 32);
                exceptions += 1;
            } else {
                assert_eq!(
                    u64::from(cell.host),
                    fact[1].as_u64().unwrap(),
                    "{ccsid} host{byte}"
                );
                assert_eq!(
                    u64::from(text),
                    fact[2].as_u64().unwrap(),
                    "{ccsid} text{byte}"
                );
            }
        }
    }
    assert_eq!(exceptions, 7);
}

/// A retained Unicode input extent can make the directly initialized pair range odd despite even declaration rules.
#[test]
fn odd_unicode_field_spans_end_with_a_broken_role() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../tests/data/display-unicode-odd-field.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 8);
    for row in rows.as_array().unwrap() {
        let mut s = state(row["ccsid"].as_u64().unwrap() as u32);
        let applied = s.apply_record(&record(&row["input_hex"])).unwrap();
        compare(&s, row);
        let field = &applied.screen.fields()[0];
        assert_eq!(field.len, row["declared_len"].as_u64().unwrap() as usize);
        assert_eq!(
            field.start + field.input_len - 1,
            row["fields"][0][1].as_u64().unwrap() as usize
        );
    }
}
/// Public span grouping never destroys a separately retained value after partial overwrite.
#[test]
fn public_unicode_spans_search_and_partial_breaks_preserve_information() {
    use crate::screen::{
        limits::ScreenLimits,
        model::{Columns, PublicContent as P},
    };
    let limits = ScreenLimits::default();
    let mut s = state(37);
    let a = s
        .apply_record(&record(&serde_json::json!([
            4, 17, 0, 0, 21, 0, 12, 217, 84, 64, 0, 52, 176, 216, 64, 220, 11
        ])))
        .unwrap();
    let snapshot = a.screen.snapshot(&limits).unwrap();
    assert!(matches!(
        snapshot.cells()[0].content,
        P::Glyph {
            ch: '𠀋',
            columns: Columns::Four
        }
    ));
    assert!(snapshot.cells()[1..4].iter().all(|c| c.content == P::Trail));
    assert_eq!(a.screen.find_text("𠀋", &limits).unwrap()[0].end, 4);
    let a = s
        .apply_record(&record(&serde_json::json!([4, 17, 0, 0, 17, 1, 2, 193])))
        .unwrap();
    let snapshot = a.screen.snapshot(&limits).unwrap();
    assert!(matches!(
        snapshot.cells()[1].content,
        P::Glyph {
            ch: 'A',
            columns: Columns::One
        }
    ));
    assert!(snapshot.cells()[0].content != P::Trail);
    assert!(!format!("{a:?}{s:?}").contains("𠀋"));
}
/// Plane-end and odd-data rejection stays atomic, with lone units replaced only at the scalar publication boundary.
#[test]
fn unicode_unit_and_plane_limits_have_no_partial_publication() {
    use crate::screen::{
        limits::ScreenLimits,
        model::{Columns, PublicContent as P},
    };
    let mut s = state(939);
    for body in [
        vec![
            4, 17, 0, 0, 17, 24, 80, 21, 0, 10, 217, 84, 64, 0, 52, 176, 111, 34,
        ],
        vec![4, 17, 0, 0, 21, 0, 9, 217, 84, 64, 0, 52, 176, 65],
    ] {
        assert!(s.apply_record(&record(&serde_json::json!(body))).is_err());
        assert!(s.frame.cells.iter().all(|c| c.host == 0));
    }
    let a = s
        .apply_record(&record(&serde_json::json!([
            4, 17, 0, 0, 21, 0, 10, 217, 84, 64, 0, 52, 176, 216, 64
        ])))
        .unwrap();
    assert!(s.frame.cells[0].translated == T::WireUnit(0xd840));
    assert!(matches!(
        a.screen.snapshot(&ScreenLimits::default()).unwrap().cells()[0].content,
        P::Glyph {
            ch: char::REPLACEMENT_CHARACTER,
            columns: Columns::Two
        }
    ));
    for ccsid in [290, 1027] {
        assert!(
            DisplayState::new(
                DisplayConfig {
                    ccsid,
                    alternate: ScreenSize::Size24x80
                },
                DisplayLimits::default()
            )
            .is_err()
        );
    }
}

/// Earlier property-disabled SBCS cases are explicitly archived; DBCS and explicit-u inputs keep their independent numeric targets.
#[test]
fn earlier_text_matrix_keeps_its_actual_property_scope() {
    let data: Value =
        serde_json::from_str(include_str!("../../tests/data/display-text.json")).unwrap();
    let (mut same, mut refused, mut retired) = (0, 0, 0);
    assert_eq!(data["cases"].as_array().unwrap().len(), 60);
    for row in data["cases"].as_array().unwrap() {
        let ccsid = row["ccsid"].as_u64().unwrap() as u32;
        if ccsid == 37 && !row["unicodeDS"].as_bool().unwrap() {
            retired += 1;
            continue;
        }
        let mut s = state(ccsid);
        s.apply_record(&record(&serde_json::json!([4, 64])))
            .unwrap();
        let result = s.apply_record(&record(&row["input"]));
        if !row["exception"].is_null() || row["sense_code"].as_u64().unwrap() != 0 {
            assert!(result.is_err(), "{}", row["id"]);
            refused += 1;
        } else {
            result.unwrap_or_else(|e| panic!("{} {e}", row["id"]));
            compare(&s, row);
            same += 1;
        }
    }
    assert_eq!((same, refused, retired), (45, 2, 13));
}

/// A separately observed PS route establishes four physical columns before the following SBCS character.
#[test]
fn independent_unicode_span_route_keeps_following_address() {
    let rows: Value =
        serde_json::from_str(include_str!("../../tests/data/display-unicode-span.json")).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 3);
    for row in rows.as_array().unwrap() {
        let mut s = state(row["ccsid"].as_u64().unwrap() as u32);
        s.apply_record(&record(&serde_json::json!([
            4, 17, 0, 0, 21, 0, 12, 217, 84, 64, 0, 52, 176, 216, 64, 220, 11
        ])))
        .unwrap();
        assert_eq!(
            s.frame.controls.write_address,
            row["afterPair"].as_u64().unwrap() as usize
        );
        s.apply_record(&record(&serde_json::json!([4, 17, 0, 0, 17, 1, 5, 193])))
            .unwrap();
        assert_eq!(
            s.frame.controls.write_address,
            row["afterA"].as_u64().unwrap() as usize
        );
        assert!(s.frame.cells[0].translated == T::WireUnit(55360));
        assert!(s.frame.cells[2].translated == T::WireUnit(56331));
        assert!(s.frame.cells[4].translated == T::Scalar('A'));
    }
}
/// Unicode introduces no temporary heap encoder: exact owned-byte reservations and text expansion fail before publication.
#[test]
fn unicode_preflight_checks_working_and_utf8_before_publication() {
    use super::{
        apply::Applied,
        error::{DisplayError, DisplayResource as R},
    };
    use crate::screen::{error::ScreenResource, model::CellSpec};
    let base = DisplayLimits::default();
    let retained = super::frame::retained_bytes(&base, 1920, 0).unwrap();
    let exact =
        2 * retained + size_of::<Applied>() + 1920 * (size_of::<CellSpec>() + size_of::<bool>());
    let body = record(&serde_json::json!([
        4, 17, 0, 0, 21, 0, 12, 217, 84, 64, 0, 52, 176, 216, 64, 220, 11
    ]));
    for (one_less, expected) in [(false, true), (true, false)] {
        let limits = DisplayLimits {
            max_working_bytes: exact - usize::from(one_less),
            ..base
        };
        let mut s = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            limits,
        )
        .unwrap();
        let result = s.apply_record(&body);
        assert_eq!(result.is_ok(), expected);
        if !expected {
            assert!(matches!(
                result,
                Err(DisplayError::Limit {
                    resource: R::WorkingBytes,
                    ..
                })
            ));
            assert!(s.frame.cells.iter().all(|c| c.host == 0));
        }
    }
    let mut s = state(37);
    s.limits.screen.max_text_bytes = 1920;
    assert!(matches!(
        s.apply_record(&record(&serde_json::json!([
            4, 17, 0, 0, 21, 0, 10, 217, 84, 64, 0, 52, 176, 111, 34
        ]))),
        Err(DisplayError::Screen(
            crate::screen::error::ScreenError::Limit {
                resource: ScreenResource::TextBytes,
                ..
            }
        ))
    ));
    assert!(s.frame.cells.iter().all(|c| c.host == 0));
}

/// A genuine DBCS supplementary scalar occupies one complete two-column pair; wire surrogate units occupy four.
#[test]
fn codec_supplementary_scalar_is_two_columns_and_wire_span_privacy_closes_all_four() {
    use crate::screen::{
        attributes::DisplayAttribute,
        field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, Progression},
        limits::ScreenLimits,
        model::{Columns, PublicContent as P},
    };
    let l = ScreenLimits::default();
    let mut s = state(1399);
    let a = s
        .apply_record(&record(&serde_json::json!([4, 17, 0, 0, 14, 179, 66, 15])))
        .unwrap();
    assert!(matches!(
        a.screen.snapshot(&l).unwrap().cells()[1].content,
        P::Glyph {
            ch: '𠀋',
            columns: Columns::Two
        }
    ));
    assert_eq!(a.screen.find_text("𠀋", &l).unwrap()[0].end, 3);
    let mut s = state(37);
    s.apply_record(&record(&serde_json::json!([
        4, 17, 0, 0, 21, 0, 12, 217, 84, 64, 0, 52, 176, 216, 64, 220, 11
    ])))
    .unwrap();
    s.frame.fields = vec![super::frame::FrameField {
        order: 0,
        either_active: false,
        exit_ready: false,
        word_wrap: false,
        pointer_aid: None,
        highlight: None,
        spec: FieldSpec {
            start: 3,
            len: 1,
            input_len: 1,
            ffw: Ffw::new(0),
            attribute: DisplayAttribute::new(0x27).unwrap(),
            dbcs: DbcsType::None,
            continued: ContinuedSegment::None,
            progress: Progression::None,
            unicode: None,
            max_return_bytes: None,
            self_check: None,
        },
    }]
    .into_boxed_slice();
    let hidden = s.screen(&l).unwrap();
    assert!(
        hidden.snapshot(&l).unwrap().cells()[..4]
            .iter()
            .all(|c| c.content == P::Blank)
    );
    assert!(hidden.find_text("𠀋", &l).unwrap().is_empty());
}
/// A retained NLS end competing with a Unicode lead uses the source's begin-first branch, avoiding a fabricated negative-index failure.
#[test]
fn unicode_lead_has_priority_over_a_retained_nls_end() {
    let mut s = state(939);
    let a = s
        .apply_record(&record(&serde_json::json!([
            4, 17, 0, 0, 17, 1, 2, 18, 5, 128, 17, 1, 1, 21, 0, 10, 217, 84, 64, 0, 52, 176, 111,
            34
        ])))
        .unwrap();
    assert!(s.frame.cells[0].nls == Some(super::frame::NlsMarker::End));
    assert_eq!(
        a.screen
            .find_text("漢", &crate::screen::limits::ScreenLimits::default())
            .unwrap()[0]
            .end,
        2
    );
}

/// NLS segment ownership and Either activation survive intervening writes instead of being reconstructed from host bytes.
#[test]
fn retained_nls_and_either_state_match_saved_control_sequences() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../tests/data/display-retained-text-control.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 12);
    let (mut accepted, mut refused) = (0, 0);
    for row in rows.as_array().unwrap() {
        let mut s = state(row["ccsid"].as_u64().unwrap() as u32);
        let mut failure = None;
        for body in row["record_bodies"].as_array().unwrap() {
            if let Err(error) = s.apply_record(&record(body)) {
                failure = Some(error);
                break;
            }
        }
        if !row["exception"].is_null() {
            assert!(matches!(
                failure,
                Some(super::error::DisplayError::InvalidAddress { .. })
            ));
            refused += 1;
            continue;
        }
        assert!(failure.is_none(), "{}", row["id"]);
        compare(&s, row);
        assert_eq!(
            s.frame.ext_nls_active,
            row["extNlsActive"].as_bool().unwrap(),
            "{} NLS segment",
            row["id"]
        );
        for (i, field) in s.frame.fields.iter().enumerate() {
            assert_eq!(
                field.either_active,
                row["fields"][i][3].as_bool().unwrap(),
                "{} Either",
                row["id"]
            );
        }
        accepted += 1;
    }
    assert_eq!((accepted, refused), (10, 2));
}
/// Forward reuse initializes retained field geometry while the incoming attribute and SBA remain incoming locations.
#[test]
fn forward_reused_field_text_initialization_uses_retained_start() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../tests/data/display-forward-field-text.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 4);
    for row in rows.as_array().unwrap() {
        let mut s = state(row["ccsid"].as_u64().unwrap() as u32);
        for body in row["record_bodies"].as_array().unwrap() {
            s.apply_record(&record(body)).unwrap();
        }
        compare(&s, row);
        let plane = plane(row, "NLSPlane");
        for (i, cell) in s.frame.cells.iter().enumerate() {
            assert_eq!(
                match cell.nls {
                    None => 0,
                    Some(super::frame::NlsMarker::Begin) => 129,
                    Some(super::frame::NlsMarker::End) => 128,
                },
                plane[i],
                "{} NLS{i}",
                row["id"]
            );
        }
    }
}
/// Empty Unicode writes still normalize a one-past-end SBA left by EA, making the following byte run valid.
#[test]
fn empty_unicode_write_applies_modulo_after_ea_at_plane_end() {
    let rows: Value = serde_json::from_str(include_str!(
        "../../tests/data/display-empty-unicode-end.json"
    ))
    .unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 3);
    for row in rows.as_array().unwrap() {
        let mut s = state(row["ccsid"].as_u64().unwrap() as u32);
        s.apply_record(&record(&row["input_hex"])).unwrap();
        compare(&s, row);
        assert_eq!(s.frame.cells[0].host, 193);
    }
}

/// Explicit WEA segment ownership survives marker clearing and CU/CF; Pure fields preserve their own inactive NLS begin.
#[test]
fn persistent_nls_flag_is_independent_of_markers_and_clear_commands() {
    let mut s = state(939);
    s.apply_record(&record(&serde_json::json!([4, 17, 0, 0, 18, 5, 129])))
        .unwrap();
    assert!(s.frame.ext_nls_active);
    for body in [
        serde_json::json!([4, 17, 0, 0, 18, 5, 0]),
        serde_json::json!([4, 80]),
        serde_json::json!([4, 64]),
    ] {
        s.apply_record(&record(&body)).unwrap();
        assert!(s.frame.ext_nls_active);
    }
    s.apply_record(&record(&serde_json::json!([4, 17, 0, 0, 18, 5, 128])))
        .unwrap();
    assert!(!s.frame.ext_nls_active);
    let mut s = state(939);
    s.apply_record(&record(&serde_json::json!([
        4, 17, 0, 0, 29, 64, 0, 130, 32, 32, 0, 6, 193
    ])))
    .unwrap();
    assert!(!s.frame.ext_nls_active);
    assert!(s.frame.cells[1].nls == Some(super::frame::NlsMarker::Begin));
}

/// Closing an active segment at SBA zero records an empty dirty interval, not an unnecessary full-frame translation.
#[test]
fn wea_end_wrap_keeps_its_empty_dirty_work_boundary() {
    let mut limits = DisplayLimits::default();
    limits.screen.max_work = 14500;
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size24x80,
        },
        limits,
    )
    .unwrap();
    s.apply_record(&record(&serde_json::json!([
        4, 17, 0, 0, 17, 24, 80, 18, 5, 129
    ])))
    .unwrap();
    assert!(s.frame.ext_nls_active);
    s.apply_record(&record(&serde_json::json!([4, 17, 0, 0, 18, 5, 128])))
        .unwrap();
    assert!(!s.frame.ext_nls_active);
    assert!(s.frame.cells[1919].nls == Some(super::frame::NlsMarker::End));
}

/// EA can leave the exclusive endpoint as SBA; WEA rejects it before any end-marker normalization (F53).
#[test]
fn wea_end_rejects_the_exclusive_plane_endpoint_atomically() {
    let rows: Value =
        serde_json::from_str(include_str!("../../tests/data/display-wea-past-end.json")).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 2);
    for row in rows.as_array().unwrap() {
        assert_eq!(row["sense_code"].as_u64().unwrap(), 268763434);
        let mut s = state(row["ccsid"].as_u64().unwrap() as u32);
        assert!(matches!(
            s.apply_record(&record(&row["input_hex"])),
            Err(super::error::DisplayError::InvalidAddress { .. })
        ));
        assert_eq!(s.frame.controls.write_address, 0);
        assert!(!s.frame.ext_nls_active);
        assert!(
            s.frame
                .cells
                .iter()
                .all(|cell| cell.host == 0 && cell.nls.is_none())
        );
    }
}

#[test]
fn remove_gui_field_does_not_consume_the_next_wtd_order() {
    let mut state = state(37);
    let body = [4, 0x11, 0, 0, 0x15, 0, 7, 0xd9, 0x5f, 0, 0, 0, 0xc1];
    let wire = build_record(2, &body, RecordOptions::default()).unwrap();
    state.apply_record(&wire).unwrap();
    assert_eq!(state.frame.cells[0].host, 0xc1);
    assert_eq!(state.frame.controls.write_address, 1);
}

#[test]
fn malformed_structured_field_preserves_the_entire_previous_record() {
    use super::error::DisplayError;

    let mut state = state(37);
    let wire = build_record(2, &[4, 0x11, 0, 0, 0xc1], RecordOptions::default()).unwrap();
    state.apply_record(&wire).unwrap();

    let field = [
        &[0, 3, 0xd9, 0x5f][..],
        &[0, 7, 0xd9, 0x5f, 0, 0],
        &[0, 7, 0xd9, 0x54, 0x40, 0, 0x04],
    ];
    for field in field {
        let body = [&[4, 0x11, 0, 0, 0xc2, 0x15][..], field].concat();
        let wire = build_record(2, &body, RecordOptions::default()).unwrap();
        assert!(matches!(
            state.apply_record(&wire),
            Err(DisplayError::InvalidOrder { .. } | DisplayError::Truncated { .. })
        ));
        assert_eq!(state.frame.cells[0].host, 0xc1);
        assert_eq!(state.frame.controls.write_address, 1);
    }
}

fn write_data_order(flags: u8, reserved: u8, data: &[u8]) -> Vec<u8> {
    let length = u16::try_from(6 + data.len()).unwrap();
    let mut order = vec![0x15];
    order.extend(length.to_be_bytes());
    order.extend([0xd9, 0x54, flags, reserved]);
    order.extend(data);
    order
}

fn apply_write_data(state: &mut DisplayState, body: &[u8]) -> super::apply::Applied {
    state
        .apply_record(&build_record(2, body, RecordOptions::default()).unwrap())
        .unwrap()
}

fn write_data_state(ccsid: u32, alternate: ScreenSize) -> DisplayState {
    DisplayState::new(DisplayConfig { ccsid, alternate }, DisplayLimits::default()).unwrap()
}

#[test]
fn ebcdic_write_data_keeps_bypass_and_mdt_and_treats_its_data_as_literal() {
    const OLD: [u8; 10] = [0xd6, 0xd3, 0xc4, 0xe5, 0xc1, 0xd3, 0xe4, 0xc5, 0xf1, 0xf2];
    for (ccsid, row, col) in [(37, 5, 10), (939, 6, 11)] {
        for (ffw, data, tail) in [
            (0x40, &[0xd5, 0xc5, 0xe6][..], &[0u8; 6][..]),
            (0x48, &[0xd5, 0xc5, 0xe6], &[0u8; 6]),
            (0x60, &[0xd5, 0xc5, 0xe6], &OLD[4..]),
            (0x40, &[], &[0u8; 9]),
            (0x40, &[0xc1, 4, 0x11, 0x40, 0x15, 0x1d, 0xc2, 0x0f], &[0]),
        ] {
            let mut state = state(ccsid);
            let start = (usize::from(row) - 1) * 80 + usize::from(col) - 1;
            let mut body = vec![4, 0x11, 0, 0, 0x11, row, col - 1, 0x1d, ffw, 0, 0x20, 0, 10];
            body.extend(OLD);
            body.extend([0x11, row, col]);
            body.extend(write_data_order(0x80, 0xff, data));
            body.push(0xe9);
            let applied = apply_write_data(&mut state, &body);
            assert!(applied.effects.is_empty());
            let host = state.frame.cells[start..start + 10]
                .iter()
                .map(|cell| cell.host)
                .collect::<Vec<_>>();
            assert_eq!(host, [data, &[0xe9], tail].concat());
            assert_eq!(state.frame.controls.write_address, start + data.len() + 1);
            assert_eq!(state.frame.fields[0].spec.ffw.modified(), ffw == 0x48);
        }

        let mut s = state(ccsid);
        let data = [0xc1, 0, 1, 0x28, 5, 0x0e, 0x45, 0x41, 0x0f];
        let mut body = vec![
            4,
            0x11,
            0,
            0,
            0x11,
            row,
            col - 1,
            0x1d,
            0x40,
            0,
            0x20,
            0,
            10,
            0x11,
            row,
            col,
        ];
        body.extend(write_data_order(0x80, 0, &data));
        apply_write_data(&mut s, &body);
        let start = (usize::from(row) - 1) * 80 + usize::from(col) - 1;
        let physical = &s.frame.cells[start..start + data.len()];
        assert!(physical.iter().map(|c| c.host).eq(data));
        assert!(
            physical[5..]
                .iter()
                .map(|c| c.dbcs)
                .eq([D::ShiftOut, D::Lead, D::Trail, D::ShiftIn]),
            "CCSID {ccsid} in the native Full Unicode profile"
        );
    }
}

#[test]
fn ebcdic_write_data_with_invalid_field_or_capacity_flushes_sense_and_keeps_prior_orders() {
    use super::effects::Effect;
    use crate::protocol::gds::build_negative_response;

    for (flags, row, column, data, sense) in [
        (0x80, 5, 11, &[0xc1][..], 0x10050140),
        (0x80, 8, 10, &[0xc1][..], 0x10050140),
        (0x00, 5, 10, &[0xc1][..], 0x10050140),
        (0x80, 5, 10, &[0xc1; 11][..], 0x10050141),
    ] {
        let mut state = state(37);
        let mut body = vec![
            4, 0x11, 0, 0, 0xc8, 0x11, 5, 9, 0x1d, 0x40, 0, 0x20, 0, 10, 0xc4, 0x11, row, column,
        ];
        body.extend(write_data_order(flags, 0, data));
        body.push(0xe9);
        let result = apply_write_data(&mut state, &body);
        assert!(
            matches!(&result.effects[..], [Effect::SendRecord(message)] if message.as_slice() == build_negative_response(sense).unwrap())
        );
        assert_eq!(state.frame.cells[0].host, 0xc8);
        assert_eq!(state.frame.cells[329].host, 0xc4);
        assert!(!state.frame.cells.iter().any(|c| c.host == 0xe9));
    }
}

#[test]
fn ebcdic_write_data_uses_maximum_return_length_and_wraps_after_the_final_cell() {
    for (ccsid, alternate, row, col, cols) in [
        (37, ScreenSize::Size24x80, 24, 77, 80),
        (939, ScreenSize::Size27x132, 27, 129, 132),
    ] {
        let mut state = write_data_state(ccsid, alternate);
        let clear = if row == 24 {
            &[4, 0x40][..]
        } else {
            &[4, 0x20, 0][..]
        };
        let mut body = clear.to_vec();
        body.extend([
            4, 0x11, 0, 0, 0x11, 5, 9, 0x1d, 0x40, 0, 0x92, 0, 0x93, 12, 0x20, 0, 6, 0x11, 5, 10,
        ]);
        body.extend(write_data_order(0x80, 0, &[0xc1; 8]));
        body.push(0xe9);
        let applied = apply_write_data(&mut state, &body);
        assert!(applied.effects.is_empty());
        let at = 4 * cols + 9;
        assert!(
            state.frame.cells[at..at + 8]
                .iter()
                .all(|cell| cell.host == 0xc1)
        );
        assert_eq!(state.frame.cells[at + 8].host, 0xe9);

        let mut body = clear.to_vec();
        body.extend([
            4, 0x11, 0, 0, 0x11, 5, 9, 0x1d, 0x40, 0, 0x92, 0x80, 0x93, 12, 0x20, 0, 6, 0x11, 5, 10,
        ]);
        body.extend(write_data_order(0x80, 0, &[]));
        let applied = apply_write_data(&mut state, &body);
        assert!(matches!(
            &applied.effects[..],
            [super::effects::Effect::SendRecord(sense)] if sense.as_slice()
                == crate::protocol::gds::build_negative_response(0x10050141).unwrap()
        ));

        body = clear.to_vec();
        body.extend([
            4,
            0x11,
            0,
            0,
            0x11,
            row,
            col - 1,
            0x1d,
            0x40,
            0,
            0x20,
            0,
            4,
            0x11,
            row,
            col,
        ]);
        body.extend(write_data_order(0x80, 0, &[0xc1, 0xc2, 0xc3, 0xc4]));
        body.push(0xe9);
        let applied = apply_write_data(&mut state, &body);
        assert!(applied.effects.is_empty());
        let len = state.frame.cells.len();
        assert!(
            state.frame.cells[len - 4..]
                .iter()
                .map(|cell| cell.host)
                .eq([0xc1, 0xc2, 0xc3, 0xc4])
        );
        assert_eq!(state.frame.cells[0].host, 0xe9);
        assert_eq!(state.frame.controls.write_address, 1);
    }
}

#[test]
fn unicode_write_data_prefers_ccsid_and_counts_code_units_at_the_field_start() {
    for (ccsid, row, col) in [(37, 5, 10), (939, 6, 11)] {
        for encoding in [1200u16, 13488, 17584] {
            let mut s = state(ccsid);
            let mut body = vec![
                4,
                0x11,
                0,
                0,
                0x11,
                row,
                col - 1,
                0x1d,
                0x48,
                0,
                0x20,
                0,
                10,
                0xc5,
                0xc5,
                0xc5,
                0xc5,
                0xc5,
                0xc5,
                0xc5,
                0xc5,
                0xc5,
                0xc5,
                0x11,
                row,
                col,
            ];
            let data = [
                encoding.to_be_bytes().as_slice(),
                &[0, 65, 0, 66, 0, 67, 0, 68, 0, 69, 0, 70],
            ]
            .concat();
            body.extend(write_data_order(0xc0, 0, &data));
            body.push(0xe9);
            let applied = apply_write_data(&mut s, &body);
            assert!(applied.effects.is_empty());
            let start = (usize::from(row) - 1) * 80 + usize::from(col) - 1;
            assert!(
                s.frame.cells[start..start + 10]
                    .iter()
                    .map(|c| c.host)
                    .eq([0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xe9, 0, 0, 0])
            );
            assert!(s.frame.fields[0].spec.ffw.modified());
            assert_eq!(s.frame.controls.write_address, start + 7);
        }
    }
}

#[test]
fn unicode_write_data_sense_preserves_the_field_when_data_would_be_lost() {
    use super::effects::Effect;
    use crate::protocol::gds::build_negative_response;

    for (ccsid, row, col) in [(37, 5, 10), (939, 6, 11)] {
        for (definition, encoding, data, sense) in [
            (&[][..], 37u16, vec![0, 65], 0x10050155),
            (&[][..], 13488, [0, 65].repeat(11), 0x10050141),
            (
                &[0x90, 0x04, 0x91, 0xb0][..],
                1200,
                [0x30, 0x42].repeat(6),
                0x10050141,
            ),
        ] {
            let mut s = state(ccsid);
            let mut body = vec![4, 0x11, 0, 0, 0xc8, 0x11, row, col - 1, 0x1d, 0x48, 0];
            body.extend(definition);
            body.extend([0x20, 0, 10, 0xc5, 0x11, row, col]);
            let data = [encoding.to_be_bytes().as_slice(), &data].concat();
            body.extend(write_data_order(0x40, 0, &data));
            body.push(0xe9);
            let applied = apply_write_data(&mut s, &body);
            assert!(matches!(
                &applied.effects[..],
                [Effect::SendRecord(message)] if message.as_slice() == build_negative_response(sense).unwrap()
            ));
            let start = (usize::from(row) - 1) * 80 + usize::from(col) - 1;
            assert_eq!(s.frame.cells[0].host, 0xc8);
            assert_eq!(s.frame.cells[start].host, 0xc5);
            assert_eq!(s.frame.cells[start + 1].host, 0);
            assert!(s.frame.fields[0].spec.ffw.modified());
            assert_eq!(s.frame.controls.write_address, start);
        }
    }
}

#[test]
fn unicode_write_data_inside_preserves_others_and_odd_data_is_atomic() {
    use super::error::DisplayError;

    for ccsid in [37, 939] {
        let mut s = state(ccsid);
        let mut body = vec![
            4, 0x11, 0, 0, 0x11, 5, 9, 0x1d, 0x40, 0, 0x20, 0, 4, 0xc4, 0xc5, 0xc6, 0xc7, 0x11, 5,
            11,
        ];
        body.extend(write_data_order(0x40, 0, &[0x04, 0xb0, 0, 65]));
        body.push(0xe9);
        let applied = apply_write_data(&mut s, &body);
        assert!(applied.effects.is_empty());
        assert!(
            s.frame.cells[329..333]
                .iter()
                .map(|c| c.host)
                .eq([0xc4, 0xc1, 0xe9, 0xc7])
        );
        let mut odd = vec![4, 0x11, 0, 0, 0xc8, 0x11, 5, 10];
        odd.extend(write_data_order(0x40, 0, &[0x04, 0xb0, 0, 65, 0xc3]));
        assert!(matches!(
            s.apply_record(&build_record(2, &odd, RecordOptions::default()).unwrap()),
            Err(DisplayError::InvalidOrder { .. })
        ));
        assert_eq!(s.frame.cells[0].host, 0);
        assert_eq!(s.frame.cells[329].host, 0xc4);
        assert_eq!(s.frame.controls.write_address, 332);
    }
}
