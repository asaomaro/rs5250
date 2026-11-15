mod support;
use serde_json::Value;
use std::collections::HashSet;
use support::{bytes, word};
use ts5250_tn5250::telnet::{
    nvt_text::{NvtCursor, nvt_text_to_wtd},
    startup::{self, StartupResponse, codes},
};
use ts5250_tn5250::{Resource, WireError, WireLimits};
fn signed(value: &Value) -> i32 {
    i32::try_from(value.as_i64().unwrap()).unwrap()
}
#[test]
fn startup_vocabulary_is_a_unique_code_set_with_three_successes() {
    let names: HashSet<_> = codes::known_startup_codes()
        .iter()
        .map(|code| String::from_utf16(code).unwrap())
        .collect();
    assert_eq!(names.len(), 29);
    assert_eq!(names.len(), codes::known_startup_codes().len());
    for code in codes::known_startup_codes() {
        assert!(codes::is_known_startup_code(code));
    }
    let successes: HashSet<_> = codes::STARTUP_SUCCESS_CODES
        .iter()
        .map(|code| String::from_utf16(code).unwrap())
        .collect();
    assert_eq!(
        successes,
        HashSet::from(["I901".to_owned(), "I902".to_owned(), "I906".to_owned()])
    );
    for name in &names {
        let raw: Vec<_> = name.encode_utf16().collect();
        assert_eq!(
            codes::is_success_startup_code(&raw),
            successes.contains(name)
        );
    }
    for raw in [
        vec![],
        vec![0xd800],
        vec![73, 57, 57, 57],
        "unknown".encode_utf16().collect(),
    ] {
        assert!(!codes::is_known_startup_code(&raw));
        assert!(!codes::is_success_startup_code(&raw));
    }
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
