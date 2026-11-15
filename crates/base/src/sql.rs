//! SQLの引用・コメント・複合文を維持して分割するnative処理。
//! 20261115-native-fresh-install D2: offsetはUTF-8 byte、要約上限はUnicode scalar数とする。

/// trim後の原文と、元入力で直接sliceできるUTF-8 byte位置。
#[derive(Debug, PartialEq, Eq)]
pub struct SqlStatement {
    pub sql: String,
    pub byte_offset: usize,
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

/// 引用・コメント・ブロックの外側にあるsemicolonだけを文の区切りにする。
pub fn split_sql_statements(text: &str) -> Vec<SqlStatement> {
    let mut out = Vec::new();
    let (mut start, mut at, mut depth) = (0, 0, 0_usize);
    let mut previous = String::new();
    while at < text.len() {
        let byte = text.as_bytes()[at];
        if matches!(byte, b'"' | b'\'') {
            at = quoted_end(text, at);
            previous.clear();
        } else if let Some(end) = comment_end(text, at) {
            at = end;
        } else if byte == b';' {
            if depth == 0 {
                push_statement(text, start, at, &mut out);
                start = at + 1;
            }
            previous.clear();
            at += 1;
        } else if word_start(text[at..].chars().next().unwrap()) {
            let end = word_end(text, at);
            let word = text[at..end].to_ascii_uppercase();
            at = end;
            match word.as_str() {
                "END" => {
                    depth = depth.saturating_sub(1);
                    if let Some((tail, end)) = word_after(text, at)
                        && TAILS.contains(&tail.as_str())
                    {
                        // ENDの修飾語を消費し、END /* comment */ IFを新しいIFとして開かない。
                        at = end;
                    }
                }
                "FOR" => {
                    if !BEFORE_FOR.contains(&previous.as_str())
                        && !word_after(text, at)
                            .is_some_and(|(word, _)| AFTER_FOR.contains(&word.as_str()))
                    {
                        depth += 1;
                    }
                }
                _ if OPENERS.contains(&word.as_str()) => depth += 1,
                _ => {}
            }
            previous = word;
        } else {
            // ASCII構文以外はscalarごとに進め、byte offsetを常に文字境界に保つ。
            at += text[at..].chars().next().unwrap().len_utf8();
        }
    }
    push_statement(text, start, text.len(), &mut out);
    out
}

/// コメントだけの断片を捨て、採用した文は原入力から直接保持する。
fn push_statement(text: &str, start: usize, end: usize, out: &mut Vec<SqlStatement>) {
    let raw = &text[start..end];
    let mut at = 0;
    while at < raw.len() {
        let tail = raw[at..].trim_start();
        at = raw.len() - tail.len();
        if let Some(end) = comment_end(raw, at) {
            at = end;
        } else {
            break;
        }
    }
    if at == raw.len() {
        return;
    }
    let sql = raw.trim();
    out.push(SqlStatement {
        sql: sql.to_owned(),
        byte_offset: start + raw.len() - raw.trim_start().len(),
    });
}

/// 見出し用に先頭コメントを除き、最大30 scalarの整形式文字列へ要約する。
pub fn summarize_sql(sql: &str) -> String {
    summarize_sql_with_limit(sql, 30)
}

/// ellipsisも上限に含める。0は空、scalar間で切るため補助文字を壊さない。
pub fn summarize_sql_with_limit(sql: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut at = 0;
    loop {
        at = sql.len() - sql[at..].trim_start().len();
        match comment_end(sql, at) {
            Some(end) => at = end,
            None => break,
        }
    }
    let flat = sql[at..].split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max_chars {
        return flat;
    }
    let mut result: String = flat.chars().take(max_chars - 1).collect();
    result.push('…');
    result
}

/// 二重化された引用符を飛ばし、閉じ忘れの文は末尾まで一つとして扱う。
fn quoted_end(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let quote = bytes[start];
    let mut at = start + 1;
    while at < bytes.len() {
        if bytes[at] == quote {
            if bytes.get(at + 1) == Some(&quote) {
                at += 2;
                continue;
            }
            return at + 1;
        }
        at += 1;
    }
    bytes.len()
}

/// 行コメントのLFは残す。blockコメントは入れ子として解釈しない。
fn comment_end(text: &str, at: usize) -> Option<usize> {
    let tail = &text[at..];
    if tail.starts_with("--") {
        Some(tail.find('\n').map_or(text.len(), |end| at + end))
    } else {
        tail.strip_prefix("/*")
            .map(|body| body.find("*/").map_or(text.len(), |end| at + 2 + end + 2))
    }
}

/// 非ASCII文字につながる語を一tokenにし、その中のIF等を予約語として開かない。
fn word_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_' || (!ch.is_ascii() && !ch.is_whitespace())
}

/// Unicode識別子やASCIIの数字/記号を分割せず、UTF-8境界を保つ。
fn word_end(text: &str, mut at: usize) -> usize {
    while let Some(ch) = text[at..].chars().next() {
        if !word_start(ch) && !ch.is_ascii_digit() && !"@#$".contains(ch) {
            break;
        }
        at += ch.len_utf8();
    }
    at
}

/// 空白・コメント直後の語とその終端を返し、呼出側の消費位置を揃える。
fn word_after(text: &str, mut at: usize) -> Option<(String, usize)> {
    loop {
        at = text.len() - text[at..].trim_start().len();
        if let Some(end) = comment_end(text, at) {
            at = end;
        } else if text[at..].chars().next().is_some_and(word_start) {
            let end = word_end(text, at);
            return Some((text[at..end].to_ascii_uppercase(), end));
        } else {
            return None;
        }
    }
}
