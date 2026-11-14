//! 原版 `packages/base/src/split-statements.ts::{splitSqlStatements,summarizeSql}`。
//! エラー位置と要約長をJSのUTF-16単位で保持する。引用・コメント・ブロックを
//! 走査する層であり、不完全なSQLを修復せずホストへ渡す。
use crate::whitespace::is_js_whitespace;

/// 原文を保持する文と、その先頭のUTF-16 unit位置。
#[derive(Debug, PartialEq, Eq)]
pub struct SqlStatement {
    pub sql: String,
    pub offset: usize,
}

const OPENERS: &[&str] = &["BEGIN", "CASE", "IF", "WHILE", "REPEAT", "LOOP"];
const TAILS: &[&str] = &["IF", "CASE", "WHILE", "FOR", "REPEAT", "LOOP"];
const BEFORE_FOR: &[&str] = &["CURSOR", "HANDLER"];
const AFTER_FOR: &[&str] = &[
    "UPDATE",
    "READ",
    "FETCH",
    "BIT",
    "SBCS",
    "MIXED",
    "GRAPHIC",
    "DATA",
    "EACH",
    "SYSTEM",
    "SQLEXCEPTION",
    "SQLWARNING",
    "SQLSTATE",
    "NOT",
];

/// 単位列を走査し、引用・コメント・複合文の外側にある区切りだけを採用する。
pub fn split_sql_statements(text: &str) -> Vec<SqlStatement> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = Vec::new();
    let mut start = 0;
    let mut at = 0;
    let mut depth = 0_usize;
    let mut previous = String::new();
    while at < units.len() {
        let c = units[at];
        if matches!(c, 34 | 39) {
            at = quoted_end(&units, at);
            previous.clear();
        } else if let Some(end) = comment_end(&units, at) {
            at = end;
        } else if c == 59 {
            if depth == 0 {
                push_statement(&units, start, at, &mut out);
                start = at + 1;
            }
            previous.clear();
            at += 1;
        } else if word_start(c) {
            let end = word_end(&units, at);
            let word = ascii_word(&units[at..end]);
            at = end;
            match word.as_str() {
                "END" => {
                    depth = depth.saturating_sub(1);
                    if TAILS.contains(&word_after(&units, at).as_str()) {
                        // 原版はlookaheadの位置へ移らず、最初のASCII語まで再走査する。
                        // コメント内の語がある場合も含め、この手順を勝手に改良しない。
                        while at < units.len() && !word_start(units[at]) {
                            at += 1;
                        }
                        at = word_end(&units, at);
                    }
                }
                "FOR" => {
                    if !BEFORE_FOR.contains(&previous.as_str())
                        && !AFTER_FOR.contains(&word_after(&units, at).as_str())
                    {
                        depth += 1;
                    }
                }
                _ if OPENERS.contains(&word.as_str()) => depth += 1,
                _ => {}
            }
            previous = word;
        } else {
            at += 1;
        }
    }
    push_statement(&units, start, units.len(), &mut out);
    out
}

/// 空白・コメントだけの断片を除き、原文とUTF-16位置を保存する。
fn push_statement(units: &[u16], start: usize, end: usize, out: &mut Vec<SqlStatement>) {
    let raw = &units[start..end];
    let mut content = Vec::new();
    let mut at = 0;
    while at < raw.len() {
        if matches!(raw[at], 34 | 39) {
            let end = quoted_end(raw, at);
            content.extend_from_slice(&raw[at..end]);
            at = end;
        } else if let Some(end) = comment_end(raw, at) {
            at = end;
        } else {
            content.push(raw[at]);
            at += 1;
        }
    }
    if trimmed(&content).is_empty() {
        return;
    }
    let leading = raw.iter().take_while(|&&unit| whitespace(unit)).count();
    // 区切りもtrim対象もBMP。元入力のsurrogate対の間には境界を置かない。
    let sql = String::from_utf16(trimmed(raw)).expect("SQL slice preserves scalar boundaries");
    out.push(SqlStatement {
        sql,
        offset: start + leading,
    });
}

/// 見出し用に先頭コメントを除き、既定長のUTF-16要約を返す。
pub fn summarize_sql(sql: &str) -> Vec<u16> {
    summarize_sql_with_limit(sql, 30)
}

/// JSのsliceと同じ単位で要約する。表示へのlossy変換は呼び出し側が選ぶ。
pub fn summarize_sql_with_limit(sql: &str, limit: i64) -> Vec<u16> {
    let units: Vec<u16> = sql.encode_utf16().collect();
    let mut at = 0;
    loop {
        while at < units.len() && whitespace(units[at]) {
            at += 1;
        }
        if starts(&units, at, b"--") {
            let Some(end) = find(&units, at, b"\n") else {
                break;
            };
            at = end + 1;
        } else if starts(&units, at, b"/*") {
            let Some(end) = find(&units, at + 2, b"*/") else {
                break;
            };
            at = end + 2;
        } else {
            break;
        }
    }
    let mut flat = flattened(&units[at..]);
    if flat.is_empty() {
        flat = flattened(&units);
    }
    if (flat.len() as i128) > i128::from(limit) {
        // i64::MINにも減算でき、負値のslice末尾を元の列長から相対計算する。
        let requested = i128::from(limit) - 1;
        let len = flat.len() as i128;
        let end = if requested < 0 {
            (len + requested).max(0)
        } else {
            requested.min(len)
        };
        flat.truncate(end as usize);
        flat.push(0x2026);
    }
    flat
}

/// 空白をASCII spaceへ圧縮し、前後を除く。
fn flattened(units: &[u16]) -> Vec<u16> {
    let mut out = Vec::new();
    let mut gap = false;
    for &unit in trimmed(units) {
        if whitespace(unit) {
            gap = true;
        } else {
            if gap {
                out.push(32);
                gap = false;
            }
            out.push(unit);
        }
    }
    out
}

/// ECMAScript trimと同じ集合を使い、位置計算と要約を揃える。
fn trimmed(mut units: &[u16]) -> &[u16] {
    while units.first().is_some_and(|&c| whitespace(c)) {
        units = &units[1..];
    }
    while units.last().is_some_and(|&c| whitespace(c)) {
        units = &units[..units.len() - 1];
    }
    units
}

/// surrogateは空白ではないため、単一unitから変換できない場合はfalseにする。
fn whitespace(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(is_js_whitespace)
}

/// 引用内の二重引用を飛ばし、閉じ忘れは末尾へ進める。
fn quoted_end(units: &[u16], start: usize) -> usize {
    let quote = units[start];
    let mut at = start + 1;
    while at < units.len() {
        if units[at] == quote {
            if units.get(at + 1) == Some(&quote) {
                at += 2;
                continue;
            }
            return at + 1;
        }
        at += 1;
    }
    units.len()
}

/// コメントであれば終端を返す。行コメントはLFを残し、入れ子は扱わない。
fn comment_end(units: &[u16], at: usize) -> Option<usize> {
    if starts(units, at, b"--") {
        Some(find(units, at, b"\n").unwrap_or(units.len()))
    } else if starts(units, at, b"/*") {
        Some(find(units, at + 2, b"*/").map_or(units.len(), |end| end + 2))
    } else {
        None
    }
}

/// ASCIIの字句だけがブロック構造を変える。
fn word_start(c: u16) -> bool {
    matches!(c, 65..=90 | 97..=122 | 95)
}
/// 識別子の途中にある数字・記号を予約語へ切り分けない。
fn word_char(c: u16) -> bool {
    word_start(c) || matches!(c, 48..=57 | 64 | 35 | 36)
}
/// 語の終端を返す。
fn word_end(units: &[u16], mut at: usize) -> usize {
    while at < units.len() && word_char(units[at]) {
        at += 1;
    }
    at
}
/// ASCII語を比較用に大文字化する。
fn ascii_word(units: &[u16]) -> String {
    units
        .iter()
        .map(|&c| (c as u8).to_ascii_uppercase() as char)
        .collect()
}
/// 空白とコメントを除いた直後の語だけを先読みする。
fn word_after(units: &[u16], mut at: usize) -> String {
    while at < units.len() {
        if whitespace(units[at]) {
            at += 1;
        } else if let Some(end) = comment_end(units, at) {
            at = end;
        } else if word_start(units[at]) {
            return ascii_word(&units[at..word_end(units, at)]);
        } else {
            break;
        }
    }
    String::new()
}
/// ASCIIの固定列に一致するかを範囲外参照なしで検査する。
fn starts(units: &[u16], at: usize, needle: &[u8]) -> bool {
    units.get(at..).is_some_and(|tail| {
        tail.len() >= needle.len() && tail.iter().zip(needle).all(|(&a, &b)| a == u16::from(b))
    })
}
/// ASCIIの区切りを現在位置以降で探す。
fn find(units: &[u16], at: usize, needle: &[u8]) -> Option<usize> {
    (at..units.len()).find(|&i| starts(units, i, needle))
}
