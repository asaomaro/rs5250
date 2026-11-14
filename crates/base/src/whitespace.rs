//! 原版のString.trimとSQLの正規表現が共有するECMAScript空白集合。
//! Rust標準の空白判定だとBOM/NELで入力の意味が変わるため、明示する。

/// ECMAScriptのWhiteSpaceとLineTerminatorに含まれるかを返す。
pub(crate) fn is_js_whitespace(ch: char) -> bool {
    matches!(ch, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}'
        | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}'
        | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
