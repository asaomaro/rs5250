//! 原版 `packages/base/src/identifier.ts::assertIdentifier` の正規化と検証。
use crate::{
    errors::{As400Error, ErrorCode},
    whitespace::is_js_whitespace,
};

/// 原版と同じ空白除去・大文字化を済ませた候補を作る。
fn normalize(value: &str) -> String {
    value.trim_matches(is_js_whitespace).to_uppercase()
}

/// SQLへ渡せるASCII許容集合と長さを検査する。先頭の数字も原版どおり許す。
fn valid(value: &str) -> bool {
    (1..=10).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b"_$#@".contains(&b))
}

/// オブジェクト名を正規化したときに妥当かを返す。
pub fn is_valid_identifier(value: &str) -> bool {
    valid(&normalize(value))
}

/// 妥当な名前を正規化して返す。不正入力の案内は入力値を保持する。
pub fn assert_identifier(value: &str, what: &str) -> Result<String, As400Error> {
    let normalized = normalize(value);
    if valid(&normalized) {
        Ok(normalized)
    } else {
        Err(As400Error::new(
            ErrorCode::ConfigError,
            format!("{what}として使えません: {value}（英大文字・数字・_$#@ の 1〜10 文字）"),
        ))
    }
}
