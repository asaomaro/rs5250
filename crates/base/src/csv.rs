//! 原版 `packages/base/src/csv-parse.ts::parseCsv` のCSV契約。
//! 行の省略と物理行番号を分け、異常な引用をデータへ黙って混ぜない。
use crate::errors::{As400Error, ErrorCode};
use std::mem::take;

/// ヘッダーと、それを除いたデータ行。列数の整合は利用側で確認する。
#[derive(Debug, PartialEq, Eq)]
pub struct CsvParseResult {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// 入力全体を解析する。I/Oや文字コード変換は呼び出し側に任せる。
pub fn parse_csv(text: &str) -> Result<CsvParseResult, As400Error> {
    let mut chars = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .chars()
        .peekable();
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut row_had_quote = false;
    // 入力長と同じ幅にする。既定i32のままだと空行の多い巨大入力で先に桁が尽きる。
    let mut physical_line = 1_usize;
    while let Some(ch) = chars.next() {
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                    if chars
                        .peek()
                        .is_some_and(|next| !matches!(next, ',' | '\r' | '\n'))
                    {
                        return Err(config_error(format!(
                            "CSV の {physical_line} 行目: 閉じ引用符の後に文字が続いています"
                        )));
                    }
                }
            } else {
                // 引用内の裸CRは原版の物理行を増やさない。外側の改行処理と統合しない。
                if ch == '\n' {
                    physical_line += 1;
                }
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if field.is_empty() => {
                quoted = true;
                row_had_quote = true;
            }
            '"' => {
                return Err(config_error(format!(
                    "CSV の {physical_line} 行目: 引用符は値の先頭にしか置けません"
                )));
            }
            ',' => record.push(take(&mut field)),
            '\r' | '\n' => {
                finish_record(&mut records, &mut record, &mut field, row_had_quote);
                row_had_quote = false;
                physical_line += 1;
                if ch == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
            }
            _ => field.push(ch),
        }
    }
    if quoted {
        return Err(config_error("CSV の引用符が閉じていません"));
    }
    if !field.is_empty() || row_had_quote || !record.is_empty() {
        finish_record(&mut records, &mut record, &mut field, row_had_quote);
    }
    let mut records = records.into_iter();
    let header = records.next().ok_or_else(|| config_error("CSV が空です"))?;
    Ok(CsvParseResult {
        header,
        rows: records.collect(),
    })
}

/// 空の物理行だけを捨てる。引用付き空値や複数の空列は保存する。
fn finish_record(
    records: &mut Vec<Vec<String>>,
    record: &mut Vec<String>,
    field: &mut String,
    quoted: bool,
) {
    record.push(take(field));
    if record.len() != 1 || !record[0].is_empty() || quoted {
        records.push(take(record));
    } else {
        record.clear();
    }
}

/// 入力を直せる失敗として返し、接続失敗と混同させない。
fn config_error(message: impl Into<String>) -> As400Error {
    As400Error::new(ErrorCode::ConfigError, message)
}
