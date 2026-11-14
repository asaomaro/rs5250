use serde_json::{Value, json};
use std::error::Error;
use ts5250_base::{
    errors::{As400Error, ErrorCode},
    identifier::{assert_identifier, is_valid_identifier},
};

fn fixtures() -> Value {
    serde_json::from_str(include_str!("../../../contracts/base/fixtures.json"))
        .expect("valid contract fixture")
}

#[test]
fn error_vocabulary_matches_original() {
    let fixture = fixtures();
    let codes = fixture["error_codes"].as_array().unwrap();
    assert_eq!(ErrorCode::ALL.len(), codes.len());
    for (code, expected) in ErrorCode::ALL.iter().zip(codes) {
        assert_eq!(code.as_str(), expected.as_str().unwrap());
        assert_eq!(ErrorCode::parse(code.as_str()), Some(*code));
        assert_eq!(ErrorCode::parse(&code.as_str().to_lowercase()), None);
    }
    for unknown in ["", "UNKNOWN", " CONFIG_ERROR", "CONFIG_ERROR "] {
        assert_eq!(ErrorCode::parse(unknown), None);
    }
}

#[test]
fn errors_preserve_message_and_cause() {
    let plain = As400Error::new(ErrorCode::ConfigError, "設定を確認してください");
    assert!(plain.source().is_none());
    let error = plain.with_cause(std::io::Error::other("underlying failure"));
    assert_eq!(error.code(), ErrorCode::ConfigError);
    assert_eq!(error.message(), "設定を確認してください");
    assert_eq!(error.to_string(), "設定を確認してください");
    assert_eq!(error.source().unwrap().to_string(), "underlying failure");
    assert!(
        error
            .source()
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .is_some()
    );
}

#[test]
fn identifiers_match_original() {
    for case in fixtures()["identifiers"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        assert_eq!(
            is_valid_identifier(input),
            case["valid"].as_bool().unwrap(),
            "{input:?}"
        );
        let actual = match assert_identifier(input, case["what"].as_str().unwrap()) {
            Ok(value) => json!({"ok":value}),
            Err(error) => json!({"error":{"code":error.code().as_str(),"message":error.message()}}),
        };
        assert_eq!(actual, case["expected"], "{input:?}");
    }
}

#[test]
fn csv_matches_original() {
    for case in fixtures()["csv"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let actual = match ts5250_base::csv::parse_csv(input) {
            Ok(value) => json!({"ok":{"header":value.header,"rows":value.rows}}),
            Err(error) => json!({"error":{"code":error.code().as_str(),"message":error.message()}}),
        };
        assert_eq!(actual, case["expected"], "{input:?}");
    }
}

#[test]
fn sql_splitting_matches_original() {
    for case in fixtures()["sql"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let actual: Vec<_> = ts5250_base::sql::split_sql_statements(input)
            .into_iter()
            .map(|s| json!({"sql":s.sql,"offset":s.offset}))
            .collect();
        assert_eq!(json!(actual), case["expected"], "{input:?}");
    }
}

#[test]
fn sql_summaries_preserve_utf16() {
    for case in fixtures()["summaries"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let actual = match case["limit"].as_i64() {
            Some(limit) => ts5250_base::sql::summarize_sql_with_limit(input, limit),
            None => ts5250_base::sql::summarize_sql(input),
        };
        assert_eq!(
            json!(actual),
            case["expected"],
            "{input:?} limit={}",
            case["limit"]
        );
    }
    assert_eq!(
        ts5250_base::sql::summarize_sql_with_limit("abc", i64::MIN),
        vec![0x2026]
    );
    assert_eq!(
        ts5250_base::sql::summarize_sql_with_limit("abc", i64::MAX),
        vec![97, 98, 99]
    );
}

#[test]
fn independent_width_tables_match_original() {
    for case in fixtures()["widths"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let actual = json!({"full":ts5250_base::width::is_full_width(input),
            "certain":ts5250_base::width::is_certain_wide_glyph(input)});
        assert_eq!(actual, case["expected"], "{input:?}");
    }
}
