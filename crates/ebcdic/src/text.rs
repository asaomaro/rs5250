//! 参照: 原版ccsid-text.tsのdecode/encodeCcsidTextとnormalizeNel。
//! UTF16の生unit、EBCDIC限定の改行変換、ICUのShiftJIS差を別々に扱う。
use crate::{CodecError, CodecErrorKind, Encoded, LineEnding, codec_for_ccsid, tables};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CcsidText {
    pub text: Vec<u16>,
    pub newline: LineEnding,
}

/// EBCDIC文字列入口が対応する集合を返す。純DBCS専用factoryとは別の契約。
pub fn is_ebcdic_ccsid(ccsid: u32) -> bool {
    codec_for_ccsid(ccsid).is_ok()
}

/// 保存用テキストの復号可否を返す。catalogのUI候補だけには限定しない。
pub fn can_decode_ccsid(ccsid: u32) -> bool {
    tables::text_table(ccsid).is_some()
        || ccsid == 1208
        || utf16_little_endian(ccsid).is_some()
        || matches!(ccsid, 932 | 943)
        || is_ebcdic_ccsid(ccsid)
}

/// 読取り専用ShiftJISを保存先として許可しない。
pub fn can_encode_ccsid(ccsid: u32) -> bool {
    !matches!(ccsid, 932 | 943) && can_decode_ccsid(ccsid)
}

fn utf16_little_endian(ccsid: u32) -> Option<bool> {
    match ccsid {
        1200 | 13488 | 17584 => Some(false),
        1202 | 13490 => Some(true),
        _ => None,
    }
}

fn invalid(ccsid: u32) -> CodecError {
    CodecError {
        kind: CodecErrorKind::InvalidText,
        ccsid,
    }
}

/// 不正なUTF/ShiftJISを拒否して復号する。NELの正規化はEBCDICだけへ適用する。
pub fn decode_ccsid_text(ccsid: u32, bytes: &[u8]) -> Result<CcsidText, CodecError> {
    let text = if let Some(table) = tables::text_table(ccsid) {
        bytes.iter().map(|b| table.decode(*b) as u16).collect()
    } else if ccsid == 1208 {
        let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
        std::str::from_utf8(bytes)
            .map_err(|_| invalid(ccsid))?
            .encode_utf16()
            .collect()
    } else if let Some(little) = utf16_little_endian(ccsid) {
        if !bytes.len().is_multiple_of(2) {
            return Err(invalid(ccsid));
        }
        // 対応BOMだけを除く。opposite BOMで指定endianを切替えると原版と違う結果になる。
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
        if char::decode_utf16(units.iter().copied()).any(|c| c.is_err()) {
            return Err(invalid(ccsid));
        }
        units
    } else if matches!(ccsid, 932 | 943) {
        let decoded = encoding_rs::SHIFT_JIS
            .decode_without_bom_handling_and_without_replacement(bytes)
            .ok_or_else(|| invalid(ccsid))?;
        // 20261114-native-ebcdic D6: 全pair実測で確定した原版ICU78.3との差。
        if decoded.contains('\u{80}') {
            return Err(invalid(ccsid));
        }
        decoded
            .encode_utf16()
            .map(|u| match u {
                0x1a => 0x1c,
                0x1c => 0x7f,
                0x7f => 0x1a,
                other => other,
            })
            .collect()
    } else {
        return Ok(normalize_nel(codec_for_ccsid(ccsid)?.decode(bytes)));
    };
    Ok(CcsidText {
        text,
        newline: LineEnding::Lf,
    })
}

/// 生UTF16を指定CCSIDへ保存する。UTF16はunitを保ち、UTF8だけ原版TextEncoder同様に修復する。
pub fn encode_ccsid_text(
    ccsid: u32,
    text: &[u16],
    newline: LineEnding,
) -> Result<Encoded, CodecError> {
    if let Some(table) = tables::text_table(ccsid) {
        let mut result = Encoded {
            bytes: Vec::with_capacity(text.len()),
            substituted: 0,
        };
        for &unit in text {
            match table.encode.get(u32::from(unit)) {
                Some(byte) => result.bytes.push(byte as u8),
                None => {
                    result.bytes.push(0x1a);
                    result.substituted += 1;
                }
            }
        }
        return Ok(result);
    }
    if ccsid == 1208 {
        // USVString化の置換を再現する。原版はこの経路のsubstitutedを常に0とする。
        return Ok(Encoded {
            bytes: String::from_utf16_lossy(text).into_bytes(),
            substituted: 0,
        });
    }
    if let Some(little) = utf16_little_endian(ccsid) {
        let bytes = text
            .iter()
            .flat_map(|u| {
                if little {
                    u.to_le_bytes()
                } else {
                    u.to_be_bytes()
                }
            })
            .collect();
        return Ok(Encoded {
            bytes,
            substituted: 0,
        });
    }
    if matches!(ccsid, 932 | 943) {
        return Err(CodecError {
            kind: CodecErrorKind::DecodeOnly,
            ccsid,
        });
    }
    let codec = codec_for_ccsid(ccsid)?;
    Ok(if newline == LineEnding::Nel {
        codec.encode(
            &text
                .iter()
                .map(|u| if *u == 10 { 0x85 } else { *u })
                .collect::<Vec<_>>(),
        )
    } else {
        codec.encode(text)
    })
}

fn normalize_nel(mut text: Vec<u16>) -> CcsidText {
    let nel = text.iter().filter(|u| **u == 0x85).count();
    let lf = text.iter().filter(|u| **u == 10).count();
    let newline = if nel > lf {
        for unit in &mut text {
            if *unit == 0x85 {
                *unit = 10;
            }
        }
        LineEnding::Nel
    } else {
        LineEnding::Lf
    };
    CcsidText { text, newline }
}
