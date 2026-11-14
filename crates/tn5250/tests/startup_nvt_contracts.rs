mod support;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use support::{assert_outcome, bytes, cases, restore, undefined, word};
use ts5250_tn5250::telnet::{
    nvt_text::{NvtCursor, nvt_text_to_wtd},
    startup::{self, StartupResponse, codes},
};
use ts5250_tn5250::{Resource, WireError, WireLimits};

/// Only exact signed i32 values enter the typed cursor; JS nonfinite/fractional observations stay separate.
fn signed(value: &Value) -> i32 {
    let n = value.as_f64().unwrap();
    assert!(
        n.is_finite()
            && !(n == 0.0 && n.is_sign_negative())
            && n.fract() == 0.0
            && n >= f64::from(i32::MIN)
            && n <= f64::from(i32::MAX)
    );
    n as i32
}
/// Preserve raw units when a test value cannot be represented by a well-formed Rust string.
fn utf16(value: &Value) -> Vec<u16> {
    value
        .as_str()
        .map(|s| s.encode_utf16().collect())
        .unwrap_or_else(|| {
            value["$utf16"]
                .as_array()
                .unwrap()
                .iter()
                .map(word)
                .collect()
        })
}
/// Tests project UTF16 explicitly instead of replacing isolated units with U+FFFD.
fn string(value: &[u16]) -> Value {
    String::from_utf16(value).map_or_else(|_| json!({"$utf16":value}), |s| json!(s))
}
/// Candidate parse projection does not impose either display or printer acceptance policy.
fn response(value: Option<StartupResponse>) -> Value {
    value.map_or_else(undefined,|value|json!({"code":string(&value.code),"system":string(&value.system),"device":string(&value.device)}))
}

#[test]
fn replay_all_normal_nvt_startup_cases_with_exact_inventory() {
    let mut counts = BTreeMap::new();
    for case in cases("nvt_startup") {
        if case["scope"] != "original_replay" {
            continue;
        }
        let operation = case["operation"].as_str().unwrap();
        *counts.entry(operation).or_insert(0usize) += 1;
        let args = restore(&case["args"]);
        let result = match operation {
            "nvt" => {
                let mut cursor = NvtCursor {
                    pos: signed(&args["pos"]),
                };
                nvt_text_to_wtd(
                    &bytes(&args["bytes"]),
                    &mut cursor,
                    word(&args["cols"]),
                    word(&args["rows"]),
                    &WireLimits::default(),
                )
                .map(|output| json!({"bytes":output,"cursor":cursor.pos}))
            }
            "nvt_sequence" => {
                let mut cursor = NvtCursor::default();
                let values: Result<Vec<_>, _> = args
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|input| {
                        nvt_text_to_wtd(&bytes(input), &mut cursor, 80, 24, &WireLimits::default())
                            .map(|output| json!({"bytes":output,"cursor":cursor.pos}))
                    })
                    .collect();
                values.map(|values| json!(values))
            }
            "parseStartupResponse" => Ok(response(startup::parse_startup_response(&bytes(&args)))),
            _ => panic!("unhandled normal startup/NVT operation"),
        };
        assert_outcome(result, &case["outcome"], case["id"].as_str().unwrap());
    }
    assert_eq!(
        counts,
        BTreeMap::from([
            ("nvt", 1552),
            ("nvt_sequence", 1),
            ("parseStartupResponse", 563)
        ])
    );
}

#[test]
fn ordered_code_vocabulary_and_every_saved_meaning_match() {
    let mut counts = BTreeMap::new();
    for case in cases("vocabulary") {
        let operation = case["operation"].as_str().unwrap();
        if !matches!(
            operation,
            "knownStartupCodes" | "STARTUP_SUCCESS_CODES" | "startupCode"
        ) || case["scope"] != "original_replay"
        {
            continue;
        }
        *counts.entry(operation).or_insert(0usize) += 1;
        let args = restore(&case["args"]);
        let value = match operation {
            "knownStartupCodes" => json!(
                codes::known_startup_codes()
                    .iter()
                    .map(|code| string(code))
                    .collect::<Vec<_>>()
            ),
            "STARTUP_SUCCESS_CODES" => json!(
                codes::STARTUP_SUCCESS_CODES
                    .iter()
                    .map(|code| string(code))
                    .collect::<Vec<_>>()
            ),
            "startupCode" => {
                let code = utf16(&args[0]);
                json!({"meaning":codes::startup_code_meaning(&code),"known":codes::is_known_startup_code(&code),"success":codes::is_success_startup_code(&code)})
            }
            _ => unreachable!(),
        };
        assert_outcome(Ok(value), &case["outcome"], case["id"].as_str().unwrap());
    }
    assert_eq!(
        counts,
        BTreeMap::from([
            ("knownStartupCodes", 1),
            ("STARTUP_SUCCESS_CODES", 1),
            ("startupCode", 33)
        ])
    );
    assert_eq!(codes::known_startup_codes().len(), 29);
    assert_eq!(codes::STARTUP_SUCCESS_CODES.len(), 3);
    for name in [
        "constructor",
        "toString",
        "hasOwnProperty",
        "__proto__",
        "i902",
        " I902",
        "",
    ] {
        let raw: Vec<_> = name.encode_utf16().collect();
        assert!(!codes::is_known_startup_code(&raw));
        assert!(!codes::is_success_startup_code(&raw));
        assert_eq!(
            codes::startup_code_meaning(&raw),
            "unknown startup response"
        );
    }
    assert!(!codes::is_known_startup_code(&[0xd800]));
    assert_eq!(
        codes::startup_code_meaning(&[0xdc00]),
        "unknown startup response"
    );
}

#[test]
fn all_3072_independent_acs_nvt_outputs_and_cursors_match() {
    let corrections: Value = serde_json::from_str(include_str!(
        "../../../contracts/tn5250-wire/corrections.json"
    ))
    .unwrap();
    let family = corrections["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|family| family["id"] == "nvt_wtd")
        .unwrap();
    let cases = family["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 3072);
    for case in cases {
        let input = &case["input"];
        let mut cursor = NvtCursor {
            pos: signed(&input["cursor"]),
        };
        let output = nvt_text_to_wtd(
            &bytes(&input["input"]),
            &mut cursor,
            word(&input["cols"]),
            word(&input["rows"]),
            &WireLimits::default(),
        )
        .unwrap();
        assert_eq!(output, bytes(&case["expected"]["wtd"]), "{}", case["id"]);
        assert_eq!(
            cursor.pos,
            signed(&case["expected"]["next_cursor"]),
            "{}",
            case["id"]
        );
    }
}

/// Check typed resource identity without matching external data or secret-bearing messages.
fn limit(error: WireError, expected: Resource, expected_limit: usize) {
    assert!(
        matches!(error,WireError::LimitExceeded{resource,limit}if resource==expected&&limit==expected_limit)
    );
}
#[test]
fn invalid_geometry_and_both_budgets_preserve_cursor_on_every_rejection() {
    for invalid in [
        json!(-0.0),
        json!(0.5),
        json!(2147483648.0),
        json!(-2147483649.0),
    ] {
        assert!(std::panic::catch_unwind(|| signed(&invalid)).is_err());
    }
    assert_eq!(signed(&json!(i32::MIN)), i32::MIN);
    assert_eq!(signed(&json!(i32::MAX)), i32::MAX);
    for (cols, rows) in [(0, 24), (80, 0), (256, 24), (80, 256)] {
        let mut cursor = NvtCursor { pos: 7 };
        assert!(matches!(
            nvt_text_to_wtd(&[65], &mut cursor, cols, rows, &WireLimits::default()),
            Err(WireError::InvalidConfig { field: "geometry" })
        ));
        assert_eq!(cursor.pos, 7);
    }
    let input = [65, 5, 8, 10, 11, 12, 13, 255];
    let initial = NvtCursor { pos: -81 };
    let mut baseline = initial;
    let expected =
        nvt_text_to_wtd(&input, &mut baseline, 255, 255, &WireLimits::default()).unwrap();
    for output_limit in [expected.len() - 1, expected.len(), expected.len() + 1] {
        let limits = WireLimits {
            max_nvt_output_bytes: output_limit,
            ..Default::default()
        };
        let mut cursor = initial;
        let result = nvt_text_to_wtd(&input, &mut cursor, 255, 255, &limits);
        if output_limit < expected.len() {
            limit(result.unwrap_err(), Resource::NvtOutputBytes, output_limit);
            assert_eq!(cursor, initial);
        } else {
            assert_eq!(result.unwrap(), expected);
            assert_eq!(cursor, baseline);
        }
    }
    for input_limit in [input.len() - 1, input.len(), input.len() + 1] {
        let limits = WireLimits {
            max_input_bytes: input_limit,
            ..Default::default()
        };
        let mut cursor = initial;
        let result = nvt_text_to_wtd(&input, &mut cursor, 255, 255, &limits);
        if input_limit < input.len() {
            limit(result.unwrap_err(), Resource::InputBytes, input_limit);
            assert_eq!(cursor, initial);
        } else {
            assert_eq!(result.unwrap(), expected);
            assert_eq!(cursor, baseline);
        }
    }
    let mut cursor = initial;
    let limits = WireLimits {
        max_nvt_output_bytes: 0,
        ..Default::default()
    };
    limit(
        nvt_text_to_wtd(&[10; 4096], &mut cursor, 255, 255, &limits).unwrap_err(),
        Resource::NvtOutputBytes,
        0,
    );
    assert_eq!(cursor, initial);
    let mut cursor = initial;
    limit(
        nvt_text_to_wtd(&[10; 257], &mut cursor, 255, 255, &WireLimits::default()).unwrap_err(),
        Resource::NvtOutputBytes,
        65525,
    );
    assert_eq!(cursor, initial);
    let mut cursor = NvtCursor { pos: i32::MIN };
    let output = nvt_text_to_wtd(
        &[],
        &mut cursor,
        1,
        1,
        &WireLimits {
            max_input_bytes: 0,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(output, vec![4, 17, 0, 8, 17, 1, 1, 64, 17, 1, 1, 19, 1, 1]);
    assert_eq!(cursor.pos, 0);
}

#[test]
fn startup_all_truncations_cp037_raw_tail_trim_and_debug_are_independent() {
    let mut record = vec![0; 37];
    record[6] = 4;
    record[15..19].copy_from_slice(&[0xc9, 0xf9, 0xf0, 0xf2]);
    record[19..27].copy_from_slice(&[0x40, 0x5b, 0xc1, 0, 0xc2, 0, 0x40, 0]);
    record[27..37].copy_from_slice(&[0x40, 0x5b, 0xc3, 0, 0xc4, 0, 0x40, 0, 0x40, 0]);
    for cut in 0..=record.len() {
        let response = startup::parse_startup_response(&record[..cut]);
        if cut < 19 {
            assert!(response.is_none());
        } else {
            let parsed = response.unwrap();
            assert_eq!(parsed.code, vec![73, 57, 48, 50]);
            if cut < 37 {
                assert!(parsed.system.is_empty());
                assert!(parsed.device.is_empty());
            } else {
                assert_eq!(parsed.system, vec![32, 36, 65, 0, 66]);
                assert_eq!(parsed.device, vec![32, 36, 67, 0, 68]);
            }
        }
    }
    let parsed = startup::parse_startup_response(&record).unwrap();
    let debug = format!("{parsed:?}");
    let changed = StartupResponse {
        code: vec![88; 4],
        system: vec![89; 5],
        device: vec![90; 5],
    };
    assert_eq!(debug, format!("{changed:?}"));
    assert!(!debug.contains("I902"));
    // Candidate parsing is independent of LL/type/reserved/opcode and of known-code policy.
    record[..6].fill(0xff);
    record[7..15].fill(0xff);
    record[15..19].copy_from_slice(&[0xe9, 0xf9, 0xf9, 0xf9]);
    assert_eq!(
        startup::parse_startup_response(&record).unwrap().code,
        vec![90, 57, 57, 57]
    );
    record[15] = 0x89;
    assert!(startup::parse_startup_response(&record).is_none());
}
