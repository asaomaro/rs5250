//! 20261114-native-tn5250-wire designのraw UTF16処理。
//! ACSのunit低byte化とJava trimを保持し、孤立unitを暗黙に修復しない。
use crate::{Resource, Utf16, WireError, WireLimits};

/// Java String.trimのunit<=0020だけを両端から除き、NBSP/NEL等を残す。
pub fn java_trim(mut input: &[u16]) -> &[u16] {
    while input.first().is_some_and(|unit| *unit <= 0x20) {
        input = &input[1..];
    }
    while input.last().is_some_and(|unit| *unit <= 0x20) {
        input = &input[..input.len() - 1];
    }
    input
}

/// Substituteの有効性判定で末尾ASCII spaceだけを除き、TABや先頭spaceを残す。
pub fn trim_end_ascii_spaces(mut input: &[u16]) -> &[u16] {
    while input.last() == Some(&0x20) {
        input = &input[..input.len() - 1];
    }
    input
}

/// Unicode uppercaseの展開を両passで共有し、計数と生成の不一致を防ぐ。
fn visit_uppercase(
    input: &[u16],
    device_i_dot: bool,
    mut visit: impl FnMut(u16) -> Result<(), WireError>,
) -> Result<(), WireError> {
    for decoded in char::decode_utf16(input.iter().copied()) {
        match decoded {
            Err(lone) => visit(lone.unpaired_surrogate())?,
            Ok(ch) => {
                for upper in ch.to_uppercase() {
                    // 装置名だけACSのI-dot正規化を適用し、認証等へ一般化しない。
                    let upper = if device_i_dot && upper == '\u{130}' {
                        'I'
                    } else {
                        upper
                    };
                    let mut buffer = [0; 2];
                    for &unit in upper.encode_utf16(&mut buffer).iter() {
                        visit(unit)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// 入力とuppercase展開後を確保前に検査する。device_i_dotは装置名の追加正規化。
pub fn uppercase(
    input: &[u16],
    limits: &WireLimits,
    device_i_dot: bool,
) -> Result<Utf16, WireError> {
    let length = uppercase_length(input, limits, device_i_dot)?;
    let mut output = Vec::with_capacity(length);
    visit_uppercase(input, device_i_dot, |unit| {
        output.push(unit);
        Ok(())
    })?;
    Ok(output)
}

/// ACSの通常field用。全UTF16 unitの下位byteを残し、ENV/Telnet escapeはまだしない。
pub fn low8_units(
    input: &[u16],
    limits: &WireLimits,
    output_resource: Resource,
) -> Result<Vec<u8>, WireError> {
    limits.check(Resource::ConfigTextUnits, input.len())?;
    limits.check(output_resource, input.len())?;
    Ok(input.iter().map(|unit| *unit as u8).collect())
}

/// uppercaseの出力unit数だけを無確保で検査し、複数設定の総量を先に確認できるようにする。
pub fn uppercase_length(
    input: &[u16],
    limits: &WireLimits,
    device_i_dot: bool,
) -> Result<usize, WireError> {
    limits.check(Resource::ConfigTextUnits, input.len())?;
    let mut length = 0;
    visit_uppercase(input, device_i_dot, |_| {
        length = limits.checked_add(Resource::ConfigTextUnits, length, 1)?;
        Ok(())
    })?;
    Ok(length)
}
