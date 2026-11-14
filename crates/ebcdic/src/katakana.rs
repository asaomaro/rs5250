//! 参照: 原版katakana.tsの表示コード切替と入力拒否集合。
//! SBCSの再解釈だけを行い、混在/純DBCS codecを経由しない。
use crate::tables;

/// 生byteをカタカナ側のSBCS表で再解釈する。
pub fn katakana_char(byte: u8) -> u16 {
    tables::SB930.decode(byte) as u16
}

/// 生byteを英小文字側のSBCS表で再解釈する。
pub fn latin_char(byte: u8) -> u16 {
    tables::SB939.decode(byte) as u16
}

/// 表示コード切替の対象がカタカナ側のCCSIDかを判定する。
pub fn is_katakana_ccsid(ccsid: Option<u32>) -> bool {
    matches!(ccsid, Some(930) | Some(5026))
}

/// Katakana 290の拒否集合を完全一致で判定する。変種/キーボード選択は呼出側の責務。
pub fn is_katakana_290_invalid_char(units: &[u16]) -> bool {
    matches!(
        units,
        [0x005b | 0x005d | 0x005e | 0x0060 | 0x007b | 0x007d | 0x007e | 0x00a2]
    )
}
