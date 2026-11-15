//! Native CSS数値とHTML escape（20261115-native-fresh-install D11）。
/// 有限値は呼出前に検査する。負0は座標の余分な表現にしない。
pub(crate) fn number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        value.to_string()
    }
}
/// HTML本文/属性の5文字を数え、巨大なescape列を作る前に予算を確認できる。
pub(crate) fn escaped_len(text: &str) -> Option<usize> {
    text.chars().try_fold(0usize, |sum, ch| {
        sum.checked_add(match ch {
            '&' => 5,
            '<' | '>' => 4,
            '"' => 6,
            '\'' => 5,
            _ => ch.len_utf8(),
        })
    })
}
