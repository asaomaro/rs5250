use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use ts5250_scs::{ScsDecoder, model::*};
#[path = "support/projection.rs"]
mod projection;
fn text(units: &Value) -> String {
    String::from_utf16(
        &units
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u16)
            .collect::<Vec<_>>(),
    )
    .unwrap()
}
fn array(value: &Value) -> Vec<Value> {
    if value["encoding"] == "rle" {
        let result: Vec<_> = value["runs"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| {
                std::iter::repeat_n(r["item"].clone(), r["count"].as_u64().unwrap() as usize)
            })
            .collect();
        assert_eq!(result.len(), value["length"].as_u64().unwrap() as usize);
        result
    } else {
        value["items"].as_array().unwrap().clone()
    }
}
/// JSON値へ投影するが、文字列はUTF16のまま。field名/enum文字列だけ復元する。
fn restore(value: &Value, field: Option<&str>) -> Value {
    match value["kind"].as_str().unwrap() {
        "undefined" | "null" => Value::Null,
        "boolean" => value["value"].clone(),
        "number" => json!(f64::from_bits(
            u64::from_str_radix(value["bits"].as_str().unwrap(), 16).unwrap()
        )),
        "string" => {
            if matches!(field, Some("kind" | "weight")) {
                json!(text(&value["units"]))
            } else {
                value["units"].clone()
            }
        }
        "array" => json!(
            array(value)
                .iter()
                .map(|v| restore(v, None))
                .collect::<Vec<_>>()
        ),
        "object" => {
            let mut object = serde_json::Map::new();
            for entry in value["entries"].as_array().unwrap() {
                let key = text(&entry["key"]);
                if entry["value"]["kind"] != "undefined" {
                    object.insert(key.clone(), restore(&entry["value"], Some(&key)));
                }
            }
            Value::Object(object)
        }
        _ => panic!("unexpected tag"),
    }
}
fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            a.as_f64().unwrap().to_bits() == b.as_f64().unwrap().to_bits()
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| equal(v, w)))
        }
        _ => a == b,
    }
}
#[test]
fn original_legacy_projection_and_warnings_match_saved_contracts() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../contracts/scs/fixtures.json")).unwrap();
    // Rustのu32 CCSID外にある4入力はparent:T13のJS観測であり、このAPIへcastしない。
    assert_eq!(
        fixture["decoder"]["cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["scope"] == "js_observation")
            .count(),
        4
    );
    let mut replayed = 0;
    let mut differences = vec![];
    for case in fixture["decoder"]["cases"].as_array().unwrap() {
        if case["scope"] != "original_replay" {
            continue;
        }
        let ccsid = f64::from_bits(
            u64::from_str_radix(case["ccsid"]["bits"].as_str().unwrap(), 16).unwrap(),
        ) as u32;
        let mut decoder = match ScsDecoder::new(ccsid) {
            Ok(d) => d,
            Err(error) => {
                assert!(case["creation"].get("error").is_some(), "{}", case["id"]);
                assert!(matches!(&error,ScsError::Codec(cause) if cause.ccsid==ccsid));
                assert_eq!(
                    json!(error.to_string().encode_utf16().collect::<Vec<_>>()),
                    case["creation"]["error"]["message"]
                );
                replayed += 1;
                continue;
            }
        };
        let warnings = Arc::new(Mutex::new(vec![]));
        let sink = warnings.clone();
        decoder.set_warning_sink(Some(Arc::new(move |m| {
            sink.lock()
                .unwrap()
                .push(m.encode_utf16().collect::<Vec<_>>())
        })));
        for (index, job) in case["jobs"].as_array().unwrap().iter().enumerate() {
            warnings.lock().unwrap().clear();
            let bytes: Vec<_> = job
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b.as_u64().unwrap() as u8)
                .collect();
            let pages = decoder.decode(&bytes).unwrap();
            let got = json!(
                pages
                    .iter()
                    .map(|p| projection::page(p, false))
                    .collect::<Vec<_>>()
            );
            let expected = restore(&case["outcomes"][index]["ok"], None);
            if !equal(&got, &expected) {
                differences.push(case["id"].as_str().unwrap().to_owned());
            }
            assert_eq!(
                json!(*warnings.lock().unwrap()),
                case["outcomes"][index]["warnings"],
                "warnings {}",
                case["id"]
            );
        }
        replayed += 1;
    }
    assert!(
        differences.is_empty(),
        "legacy differences: {differences:?}"
    );
    assert_eq!(replayed, 466);
}
#[test]
fn known_corrections_match_independent_native_targets() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../contracts/scs/corrections.json")).unwrap();
    let mut checks = 0;
    for case in fixture["cases"].as_array().unwrap() {
        let mut decoder = ScsDecoder::new(case["ccsid"].as_u64().unwrap() as u32).unwrap();
        let mut jobs = vec![];
        for (i, job) in case["jobs"].as_array().unwrap().iter().enumerate() {
            let bytes: Vec<_> = job
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b.as_u64().unwrap() as u8)
                .collect();
            let pages = decoder.decode(&bytes).unwrap();
            assert_eq!(
                pages.len() as u64,
                case["expected_page_counts"][i].as_u64().unwrap(),
                "{}",
                case["id"]
            );
            jobs.push(json!(
                pages
                    .iter()
                    .map(|p| projection::page(p, true))
                    .collect::<Vec<_>>()
            ));
        }
        let jobs = json!(jobs);
        for check in case["checks"].as_array().unwrap() {
            let actual = jobs
                .pointer(check["pointer"].as_str().unwrap())
                .unwrap_or(&Value::Null);
            if let Some(expected) = check.get("equal") {
                assert!(
                    equal(actual, expected),
                    "{} {} got {actual} expected {expected}",
                    case["id"],
                    check["pointer"]
                );
            } else {
                assert_eq!(
                    actual.as_array().unwrap().len() as u64,
                    check["length"].as_u64().unwrap(),
                    "{}",
                    case["id"]
                );
            }
            checks += 1;
        }
    }
    assert_eq!(checks, 262);
}

#[test]
fn all_eof_positions_and_next_job_state_match_independent_acs_targets() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../contracts/scs/eof-corrections.json")).unwrap();
    let sentinel: Vec<_> = fixture["sentinel"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b.as_u64().unwrap() as u8)
        .collect();
    let mut count = 0;
    for case in fixture["cases"].as_array().unwrap() {
        let mut decoder =
            ScsDecoder::new(fixture["configured_ccsid"].as_u64().unwrap() as u32).unwrap();
        let warnings = Arc::new(Mutex::new(vec![]));
        let sink = warnings.clone();
        decoder.set_warning_sink(Some(Arc::new(move |message| {
            sink.lock().unwrap().push(message.to_owned())
        })));
        let input: Vec<_> = case["input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b.as_u64().unwrap() as u8)
            .collect();
        let mut jobs = vec![];
        for input in [&input[..], &sentinel[..]] {
            jobs.push(json!(
                decoder
                    .decode(input)
                    .unwrap()
                    .iter()
                    .map(|p| projection::page(p, true))
                    .collect::<Vec<_>>()
            ));
        }
        let expected =
            &fixture["expectations"][case["expectation"].as_u64().unwrap() as usize]["jobs"];
        assert!(
            equal(&json!(jobs), expected),
            "EOF {} got {} expected {expected}",
            case["id"],
            json!(jobs)
        );
        assert!(warnings.lock().unwrap().is_empty(), "{}", case["id"]);
        count += 1;
    }
    assert_eq!(count, 1132);
}

#[test]
fn remaining_intentional_cases_execute_and_preserve_unmodified_legacy_fields() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../contracts/scs/fixtures.json")).unwrap();
    let mut count = 0;
    for case in fixture["decoder"]["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        if case["scope"] != "intentional_correction" || id.starts_with("eof:") {
            continue;
        }
        let ccsid = f64::from_bits(
            u64::from_str_radix(case["ccsid"]["bits"].as_str().unwrap(), 16).unwrap(),
        ) as u32;
        let mut decoder = ScsDecoder::new(ccsid).unwrap();
        for (index, job) in case["jobs"].as_array().unwrap().iter().enumerate() {
            let bytes: Vec<_> = job
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b.as_u64().unwrap() as u8)
                .collect();
            if id == "vertical-over-max" {
                assert!(matches!(
                    decoder.decode(&bytes),
                    Err(ScsError::LimitExceeded {
                        resource: Resource::RowSlots,
                        limit: 32767
                    })
                ));
                continue;
            }
            let pages = decoder.decode(&bytes).unwrap();
            for page in &pages {
                paint_extent(page).unwrap();
            }
            match id {
                "byte:ff" => assert_eq!(pages[0].lines, [vec![65, 32, 66]]),
                "codec:290" => assert_eq!(pages[0].lines, [vec![65, 32, 0x6a5f, 32, 66]]),
                "vector:dbcs-control-trail" => {
                    assert_eq!(pages.len(), 2);
                    assert!(pages.iter().all(|p| p.rows == 0));
                }
                "vector:dbcs-undefined" => assert_eq!(pages[0].lines, [vec![32, 0x30fb]]),
                _ if id.starts_with("dbcs-trail:") => {
                    let control = id
                        .strip_prefix("dbcs-trail:")
                        .unwrap()
                        .parse::<u8>()
                        .unwrap();
                    let expected_count = match control {
                        3 | 43 | 53 => 0,
                        12 => 2,
                        _ => 1,
                    };
                    assert_eq!(pages.len(), expected_count, "{id}");
                    if control == 15 {
                        assert_eq!(pages[0].lines, [vec![32, 32, 65]]);
                    } else {
                        assert!(pages.iter().all(|p| p.rows == 0), "{id}");
                    }
                }
                _ => {
                    let got = json!(
                        pages
                            .iter()
                            .map(|p| projection::page(p, false))
                            .collect::<Vec<_>>()
                    );
                    let expected = restore(&case["outcomes"][index]["ok"], None);
                    assert!(
                        equal(&got, &expected),
                        "legacy {id} got {got} expected {expected}"
                    );
                    if let Some(factors) = id.strip_prefix("command:sfss:") {
                        let factors: Vec<u8> =
                            factors.split(':').map(|n| n.parse().unwrap()).collect();
                        let factor = |n| match n {
                            8 => FontScale::Half,
                            32 => FontScale::Double,
                            _ => FontScale::Normal,
                        };
                        let (x, y) = (factor(factors[0]), factor(factors[1]));
                        if x == FontScale::Normal && y == FontScale::Normal {
                            assert!(pages[0].paint.is_none());
                        } else {
                            let glyph = pages[0].paint.as_ref().unwrap()[0]
                                .as_ref()
                                .unwrap()
                                .glyphs
                                .last()
                                .unwrap();
                            assert_eq!((glyph.scale_x, glyph.scale_y), (x, y));
                            assert_eq!(glyph.text, [66]);
                        }
                    }
                }
            }
        }
        count += 1;
    }
    assert_eq!(count, 51);
}

fn limited(resource: Resource, limit: usize) -> ScsDecoder {
    let mut limits = ScsLimits::default();
    match resource {
        Resource::InputBytes => limits.max_input_bytes = limit,
        Resource::Pages => limits.max_pages = limit,
        Resource::MaterializedCells => limits.max_materialized_cells = limit,
        Resource::RecordedGlyphs => limits.max_recorded_glyphs = limit,
        Resource::DecorRecords => limits.max_decor_records = limit,
        Resource::RowSlots => limits.max_row_slots = limit,
        Resource::OutputTextUnits => limits.max_output_text_units = limit,
        Resource::HtmlUnits => limits.max_html_units = limit,
    }
    ScsDecoder::with_limits(939, limits).unwrap()
}
fn exceeds(resource: Resource, limit: usize, input: &[u8]) {
    assert_eq!(
        limited(resource, limit).decode(input),
        Err(ScsError::LimitExceeded { resource, limit }),
        "{resource:?}"
    );
}
#[test]
fn budgets_reject_before_growth_and_accumulate_across_pages_but_not_jobs() {
    exceeds(Resource::InputBytes, 0, &[193]);
    exceeds(Resource::Pages, 0, &[12]);
    exceeds(Resource::Pages, 1, &[12, 12]);
    exceeds(Resource::MaterializedCells, 1, &[193, 194]);
    exceeds(Resource::MaterializedCells, 1, &[193, 12, 194]);
    exceeds(Resource::RecordedGlyphs, 1, &[193, 13, 194]);
    exceeds(Resource::RecordedGlyphs, 1, &[193, 12, 194]);
    exceeds(Resource::RowSlots, 1, &[21, 193]);
    exceeds(Resource::RowSlots, 1, &[193, 12, 194]);
    exceeds(Resource::OutputTextUnits, 0, &[193]);
    exceeds(Resource::OutputTextUnits, 1, &[193, 12, 194]);
    // 各mark、古いglyph、新規RowDecor、H/VRule、pending縦線を課金する。
    exceeds(Resource::DecorRecords, 1, &[14, 15]);
    exceeds(Resource::DecorRecords, 1, &[193, 13, 194]);
    let horizontal = [43, 253, 8, 0, 0, 128, 0, 0, 0, 144];
    exceeds(Resource::DecorRecords, 1, &horizontal);
    let repeated: Vec<_> = horizontal.into_iter().chain(horizontal).collect();
    exceeds(Resource::DecorRecords, 2, &repeated);
    let vertical = [43, 253, 6, 0, 0, 64, 0, 144, 21, 43, 253, 2, 0];
    exceeds(Resource::DecorRecords, 2, &vertical);
    let mut amplification = vec![43, 253, 6, 0, 0, 64, 0, 144];
    amplification.extend(std::iter::repeat_n(21, 32766));
    amplification.extend([43, 253, 2, 0]);
    exceeds(Resource::DecorRecords, 2, &amplification);
    // 本文の末尾空白は出力unit予算に入れず、原版のtrim後の値へ課金する。
    assert_eq!(
        limited(Resource::OutputTextUnits, 1)
            .decode(&[193, 64, 64])
            .unwrap()[0]
            .lines,
        [vec![65]]
    );
    assert_eq!(
        limited(Resource::OutputTextUnits, 0)
            .decode(&[64, 64])
            .unwrap()[0]
            .lines,
        [Vec::<u16>::new()]
    );
    assert!(limited(Resource::HtmlUnits, 0).decode(&[193]).is_ok());
    assert_eq!(
        limited(Resource::RowSlots, 0).decode(&[21, 21]).unwrap(),
        []
    );
    let mut job = limited(Resource::Pages, 1);
    assert!(job.decode(&[193, 12]).is_ok());
    assert!(job.decode(&[194, 12]).is_ok());
    assert!(
        limited(Resource::InputBytes, 0)
            .decode(&[])
            .unwrap()
            .is_empty()
    );
}
#[test]
fn warning_panic_and_resource_error_keep_processed_spcc_without_leaking_job_state() {
    let input = [43, 253, 4, 3, 0, 0, 43, 7];
    let mut decoder = ScsDecoder::new(939).unwrap();
    decoder.set_warning_sink(Some(Arc::new(|_| panic!("synthetic warning callback"))));
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decoder.decode(&input))).is_err()
    );
    decoder.set_warning_sink(None);
    assert_eq!(
        decoder.decode(&[14, 69, 121, 15, 193]).unwrap()[0].lines,
        [vec![0x6a5f, 65]]
    );
    let mut decoder = limited(Resource::RecordedGlyphs, 1);
    assert!(decoder.decode(&[43, 253, 4, 3, 0, 0, 193, 194]).is_err());
    assert_eq!(
        decoder.decode(&[14, 69, 121, 15]).unwrap()[0].lines,
        [vec![0x6a5f]]
    );
}
#[test]
fn wide_continuation_overlap_and_repeated_paints_keep_full_order_without_legacy_glyph() {
    let mut decoder = ScsDecoder::new(939).unwrap();
    let page = decoder
        .decode(&[43, 253, 4, 3, 0, 0, 14, 69, 121, 15, 52, 192, 2, 193])
        .unwrap()
        .remove(0);
    assert_eq!(page.lines, [vec![0x6a5f, 65]]);
    assert!(page.decor.is_none());
    let glyphs = &page.paint.as_ref().unwrap()[0].as_ref().unwrap().glyphs;
    assert_eq!(glyphs.len(), 2);
    assert_eq!((glyphs[0].x, glyphs[1].x), (0.0, 1.0));
    assert_eq!(
        (glyphs[0].columns, glyphs[1].columns),
        (GlyphColumns::Dbcs2, GlyphColumns::Sbcs1)
    );
    let repeated: Vec<_> = std::iter::repeat_n([193, 13], 8192).flatten().collect();
    let page = decoder.decode(&repeated).unwrap().remove(0);
    assert_eq!(page.paint.unwrap()[0].as_ref().unwrap().glyphs.len(), 8192);
}
