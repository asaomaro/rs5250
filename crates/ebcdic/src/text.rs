//! Nativeテキスト変換。819のACS直接対応とIBM932/943の数値表を使う。
//! 20261115-native-fresh-install D2/D7: 保存用文字列はRust String、raw wire型とは分ける。
use crate::{CodecError, CodecErrorKind, Encoded, LineEnding, codec_for_ccsid, tables};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CcsidText {
    pub text: String,
    pub newline: LineEnding,
}

/// EBCDICの混在/SBCS文字列として使えるCCSIDかを返す。
pub fn is_ebcdic_ccsid(ccsid: u32) -> bool {
    codec_for_ccsid(ccsid).is_ok()
}

/// catalog候補と切り離して、実装済の復号形式を返す。
pub fn can_decode_ccsid(ccsid: u32) -> bool {
    ccsid == 819
        || tables::text_table(ccsid).is_some()
        || ccsid == 1208
        || utf16_little_endian(ccsid).is_some()
        || tables::mbcs_table(ccsid).is_some()
        || is_ebcdic_ccsid(ccsid)
}

/// 対応する全形式にnative符号化表がある。
pub fn can_encode_ccsid(ccsid: u32) -> bool {
    can_decode_ccsid(ccsid)
}

/// 指定CCSIDのbyte順を守り、逆BOMを見ても自動判別しない。
fn utf16_little_endian(ccsid: u32) -> Option<bool> {
    match ccsid {
        1200 | 13488 | 17584 => Some(false),
        1202 | 13490 => Some(true),
        _ => None,
    }
}

/// 不正textを、呼出し側が接続/設定errorと区別できる形へする。
fn invalid(ccsid: u32) -> CodecError {
    CodecError {
        kind: CodecErrorKind::InvalidText,
        ccsid,
    }
}

/// 不正UTF/MBCSを拒否し、EBCDICだけにNELの読み取り正規化を適用する。
pub fn decode_ccsid_text(ccsid: u32, bytes: &[u8]) -> Result<CcsidText, CodecError> {
    let text = if ccsid == 819 {
        bytes.iter().map(|&byte| char::from(byte)).collect()
    } else if let Some(table) = tables::text_table(ccsid) {
        bytes
            .iter()
            .map(|b| char::from_u32(table.decode(*b)).expect("validated mapping scalar"))
            .collect()
    } else if ccsid == 1208 {
        let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
        std::str::from_utf8(bytes)
            .map_err(|_| invalid(ccsid))?
            .to_owned()
    } else if let Some(little) = utf16_little_endian(ccsid) {
        if !bytes.len().is_multiple_of(2) {
            return Err(invalid(ccsid));
        }
        let bom = if little { [0xff, 0xfe] } else { [0xfe, 0xff] };
        let bytes = bytes.strip_prefix(&bom).unwrap_or(bytes);
        let units: Vec<_> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                if little {
                    u16::from_le_bytes(*pair)
                } else {
                    u16::from_be_bytes(*pair)
                }
            })
            .collect();
        String::from_utf16(&units).map_err(|_| invalid(ccsid))?
    } else if let Some(table) = tables::mbcs_table(ccsid) {
        let mut text = String::new();
        let mut at = 0;
        while at < bytes.len() {
            let single = table.decode.get(0x10000 | u32::from(bytes[at]));
            let cp = if let Some(cp) = single {
                at += 1;
                cp
            } else {
                let second = bytes.get(at + 1).ok_or_else(|| invalid(ccsid))?;
                let key = 0x20000 | u32::from(u16::from_be_bytes([bytes[at], *second]));
                let cp = table.decode.get(key).ok_or_else(|| invalid(ccsid))?;
                at += 2;
                cp
            };
            text.push(char::from_u32(cp).expect("validated mapping scalar"));
        }
        text
    } else {
        let units = codec_for_ccsid(ccsid)?.decode(bytes);
        return Ok(normalize_nel(
            String::from_utf16(&units).expect("codec emits valid Unicode"),
        ));
    };
    Ok(CcsidText {
        text,
        newline: LineEnding::Lf,
    })
}

/// Rust文字列を保存する。未対応scalarは一文字一置換として必ず数える。
pub fn encode_ccsid_text(
    ccsid: u32,
    text: &str,
    newline: LineEnding,
) -> Result<Encoded, CodecError> {
    if ccsid == 819 || tables::text_table(ccsid).is_some() {
        let mut result = Encoded {
            bytes: Vec::new(),
            substituted: 0,
        };
        for ch in text.chars() {
            let byte = if ccsid == 819 {
                u8::try_from(u32::from(ch)).ok()
            } else {
                tables::text_table(ccsid)
                    .unwrap()
                    .encode
                    .get(u32::from(ch))
                    .map(|b| b as u8)
            };
            if let Some(byte) = byte {
                result.bytes.push(byte);
            } else {
                result.bytes.push(0x1a);
                result.substituted += 1;
            }
        }
        return Ok(result);
    }
    if ccsid == 1208 {
        return Ok(Encoded {
            bytes: text.as_bytes().to_vec(),
            substituted: 0,
        });
    }
    if let Some(little) = utf16_little_endian(ccsid) {
        return Ok(Encoded {
            bytes: text
                .encode_utf16()
                .flat_map(|u| {
                    if little {
                        u.to_le_bytes()
                    } else {
                        u.to_be_bytes()
                    }
                })
                .collect(),
            substituted: 0,
        });
    }
    if let Some(table) = tables::mbcs_table(ccsid) {
        let mut result = Encoded {
            bytes: Vec::new(),
            substituted: 0,
        };
        for ch in text.chars() {
            if let Some(packed) = table.encode.get(u32::from(ch)) {
                if packed >> 16 == 2 {
                    result.bytes.push((packed >> 8) as u8);
                }
                result.bytes.push(packed as u8);
            } else {
                // 両IBM UCMの既定subchar。flag2/subchar1を正常mappingへ混ぜない（D6）。
                result.bytes.extend_from_slice(&[0xfc, 0xfc]);
                result.substituted += 1;
            }
        }
        return Ok(result);
    }
    let codec = codec_for_ccsid(ccsid)?;
    let units: Vec<_> = text
        .encode_utf16()
        .map(|unit| {
            if newline == LineEnding::Nel && unit == 10 {
                0x85
            } else {
                unit
            }
        })
        .collect();
    Ok(codec.encode(&units))
}

/// EBCDICの改行候補を比較し、優勢なNELだけをLFへ揃える。
fn normalize_nel(text: String) -> CcsidText {
    let nel = text.chars().filter(|&ch| ch == '\u{85}').count();
    let lf = text.chars().filter(|&ch| ch == '\n').count();
    if nel > lf {
        CcsidText {
            text: text.replace('\u{85}', "\n"),
            newline: LineEnding::Nel,
        }
    } else {
        CcsidText {
            text,
            newline: LineEnding::Lf,
        }
    }
}
