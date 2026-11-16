//! 参照: 原版codec.tsのSbcsCodec/DbcsCodecとpure-dbcs.tsのPureDbcsCodec。
//! byte/pairの数値表とUTF16文字列を分け、20261114-native-ebcdic D2の切詰めを持ち込まない。
use crate::tables::{self, DbcsTable, SbcsTable};
use std::fmt;

pub const SO: u8 = 0x0e;
pub const SI: u8 = 0x0f;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub substituted: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecErrorKind {
    UnsupportedCcsid,
    /// 純DBCS専用factoryへ、未登録または混在/SBCSのCCSIDを渡した。
    UnsupportedPureDbcsCcsid,
    InvalidText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodecError {
    pub kind: CodecErrorKind,
    pub ccsid: u32,
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            CodecErrorKind::UnsupportedCcsid => write!(
                f,
                "unsupported CCSID {} (supported: 37, 273, 290, 1027, 930, 939, 1399, 931, 5035, 5026)",
                self.ccsid
            ),
            CodecErrorKind::UnsupportedPureDbcsCcsid => write!(
                f,
                "unsupported pure DBCS CCSID {} (supported: 16684, 300)",
                self.ccsid
            ),
            CodecErrorKind::InvalidText => write!(f, "invalid text for CCSID {}", self.ccsid),
        }
    }
}
impl std::error::Error for CodecError {}

#[derive(Clone, Copy)]
enum Kind {
    Sbcs(&'static SbcsTable),
    Mixed {
        sbcs: &'static SbcsTable,
        dbcs: &'static DbcsTable,
        decode_300: bool,
    },
    Pure {
        dbcs: &'static DbcsTable,
        patch_300: bool,
    },
}

#[derive(Clone, Copy)]
pub struct Codec {
    ccsid: u32,
    kind: Kind,
}

impl fmt::Debug for Codec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Codec")
            .field("ccsid", &self.ccsid)
            .field("is_dbcs", &self.is_dbcs())
            .finish()
    }
}

/// Only byte occupation crosses into strict.rs; the mapping tables and Kind stay owned here.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodecMode {
    Sbcs,
    Mixed,
    Pure,
}
/// One mapped scalar before mixed shift state is applied by the consumer.
#[derive(Clone, Copy)]
pub(crate) enum ScalarBytes {
    Single(u8),
    Pair([u8; 2]),
}

/// 対応CCSIDのcodecを得る。aliasの識別子も原版のcanonical値を返す。
pub fn codec_for_ccsid(ccsid: u32) -> Result<Codec, CodecError> {
    let (canonical, kind) = match ccsid {
        37 => (37, Kind::Sbcs(&tables::SB37)),
        273 => (273, Kind::Sbcs(&tables::SB273)),
        290 => (290, Kind::Sbcs(&tables::SB930)),
        1027 => (1027, Kind::Sbcs(&tables::SB939)),
        930 | 5026 => (930, mixed(&tables::SB930, &tables::DB930, true)),
        939 | 931 | 5035 => (939, mixed(&tables::SB939, &tables::DB939, true)),
        1399 => (1399, mixed(&tables::SB1399, &tables::DB1399, false)),
        _ => {
            return Err(CodecError {
                kind: CodecErrorKind::UnsupportedCcsid,
                ccsid,
            });
        }
    };
    Ok(Codec {
        ccsid: canonical,
        kind,
    })
}

/// GRAPHIC列の純DBCS codecを得る。1399のDBCS部を共有し、300の差分だけ重ねる。
pub fn pure_dbcs_codec_for_ccsid(ccsid: u32) -> Result<Codec, CodecError> {
    if !is_pure_dbcs_ccsid(ccsid) {
        return Err(CodecError {
            kind: CodecErrorKind::UnsupportedPureDbcsCcsid,
            ccsid,
        });
    }
    Ok(Codec {
        ccsid,
        kind: Kind::Pure {
            dbcs: &tables::DB1399,
            patch_300: ccsid == 300,
        },
    })
}

/// 原版pureDbcsCodecForCcsidと同じ純DBCS集合を判定する。
pub fn is_pure_dbcs_ccsid(ccsid: u32) -> bool {
    matches!(ccsid, 16684 | 300)
}

fn mixed(sbcs: &'static SbcsTable, dbcs: &'static DbcsTable, decode_300: bool) -> Kind {
    Kind::Mixed {
        sbcs,
        dbcs,
        decode_300,
    }
}

/// 有効なsurrogate対だけをまとめる。孤立unitはその値のまま置換判定へ渡す。
pub(crate) fn code_points(units: &[u16]) -> impl Iterator<Item = u32> + '_ {
    char::decode_utf16(units.iter().copied()).map(|c| match c {
        Ok(c) => u32::from(c),
        Err(e) => u32::from(e.unpaired_surrogate()),
    })
}

fn append_code_point(out: &mut Vec<u16>, cp: u32) {
    let mut pair = [0; 2];
    out.extend_from_slice(
        char::from_u32(cp)
            .expect("validated mapping scalar")
            .encode_utf16(&mut pair),
    );
}

impl Codec {
    /// 原版factoryのcanonical CCSIDを返す。
    pub fn ccsid(&self) -> u32 {
        self.ccsid
    }

    /// 混在または純DBCS codecかを示す。SO/SIの有無とは別の分類。
    pub fn is_dbcs(&self) -> bool {
        !matches!(self.kind, Kind::Sbcs(_))
    }

    /// SBCS部分を1byte復号する。SBCS部分を持たない純DBCSではFFFDを返す。
    pub fn decode_byte(&self, byte: u8) -> u32 {
        self.sbcs_scalar(byte).unwrap_or(0xfffd)
    }
    /// ACS scalar deltas belong to this shared owner, not to individual strict/text/field consumers (20261116-native-hostserver-program/01-pure-program D3).
    fn sbcs_scalar(&self, byte: u8) -> Option<u32> {
        let table = match self.kind {
            Kind::Sbcs(table) | Kind::Mixed { sbcs: table, .. } => table,
            Kind::Pure { .. } => return None,
        };
        if matches!(byte, SO | SI) {
            return Some(u32::from(byte));
        }
        if matches!(self.kind, Kind::Mixed { .. })
            && matches!(self.ccsid, 930 | 939)
            && byte == 0xe1
        {
            return Some(0x20ac);
        }
        Some(table.decode(byte))
    }
    /// The inverse scalar delta is shared with both encoders while retaining the table's existing preferred-byte choices.
    fn sbcs_byte(&self, scalar: u32) -> Option<u8> {
        let table = match self.kind {
            Kind::Sbcs(table) | Kind::Mixed { sbcs: table, .. } => table,
            Kind::Pure { .. } => return None,
        };
        if matches!(scalar, 0x0e | 0x0f) {
            return u8::try_from(scalar).ok();
        }
        if matches!(self.kind, Kind::Mixed { .. })
            && matches!(self.ccsid, 930 | 939)
            && scalar == 0x20ac
        {
            return Some(0xe1);
        }
        table
            .encode
            .get(scalar)
            .and_then(|byte| u8::try_from(byte).ok())
    }

    /// DBCS pairを数値へ変換する。未知pairはFFFD、SBCS codecはNone。
    pub fn decode_dbcs_pair(&self, b1: u8, b2: u8) -> Option<u32> {
        if self.mode() == CodecMode::Sbcs {
            None
        } else {
            Some(self.pair_scalar(b1, b2).unwrap_or(0xfffd))
        }
    }

    /// Keep a missing sparse mapping distinct from a mapped replacement scalar for strict consumers.
    pub(crate) fn pair_scalar(&self, b1: u8, b2: u8) -> Option<u32> {
        let (dbcs, decode_300) = match self.kind {
            Kind::Sbcs(_) => return None,
            Kind::Mixed {
                dbcs, decode_300, ..
            } => (dbcs, decode_300),
            Kind::Pure { dbcs, patch_300 } => (dbcs, patch_300),
        };
        let pair = u32::from(u16::from_be_bytes([b1, b2]));
        (if decode_300 {
            tables::DECODE300.get(pair)
        } else {
            None
        })
        .or_else(|| dbcs.decode.get(pair))
    }
    /// Reveal only the protocol family needed to account for shift bytes, not the private table layout.
    pub(crate) fn mode(&self) -> CodecMode {
        match self.kind {
            Kind::Sbcs(_) => CodecMode::Sbcs,
            Kind::Mixed { .. } => CodecMode::Mixed,
            Kind::Pure { .. } => CodecMode::Pure,
        }
    }
    /// Dense SBCS tables use FFFD for replacement positions; strict consumers reject those, while sparse pairs retain actual membership.
    pub(crate) fn single_scalar(&self, byte: u8) -> Option<u32> {
        self.sbcs_scalar(byte).filter(|scalar| *scalar != 0xfffd)
    }
    /// Share the existing SBCS-first encode preference without allocating or reconstructing reverse tables.
    pub(crate) fn scalar_bytes(&self, scalar: u32) -> Option<ScalarBytes> {
        if let Some(byte) = self.sbcs_byte(scalar) {
            return Some(ScalarBytes::Single(byte));
        }
        self.encode_dbcs_char(scalar)
            .map(|pair| ScalarBytes::Pair(pair.to_be_bytes()))
    }

    /// DBCS方向の表だけを調べる。SBCS優先の選択はencodeが担う。
    pub fn encode_dbcs_char(&self, cp: u32) -> Option<u16> {
        match self.kind {
            Kind::Sbcs(_) => None,
            Kind::Mixed { dbcs, .. } => {
                dbcs.encode.get(cp).map(|pair| u16::try_from(pair).unwrap())
            }
            Kind::Pure { dbcs, patch_300 } => (if patch_300 {
                tables::ENCODE300.get(cp)
            } else {
                None
            })
            .or_else(|| dbcs.encode.get(cp))
            .map(|pair| u16::try_from(pair).unwrap()),
        }
    }

    /// 一callで完結する復号。不完全な末尾pairもFFFDで可視化し、情報を黙殺しない。
    pub fn decode(&self, bytes: &[u8]) -> Vec<u16> {
        if self.mode() == CodecMode::Sbcs {
            return bytes.iter().map(|b| self.decode_byte(*b) as u16).collect();
        }
        if let Kind::Pure { .. } = self.kind {
            let mut out = Vec::new();
            // 純DBCSはSO/SIもpairのdata。chunk境界の保持は上位stream decoderの責務。
            for pair in bytes.as_chunks::<2>().0 {
                append_code_point(&mut out, self.decode_dbcs_pair(pair[0], pair[1]).unwrap());
            }
            if !bytes.len().is_multiple_of(2) {
                out.push(0xfffd);
            }
            return out;
        }
        let mut out = Vec::new();
        let mut dbcs = false;
        let mut pos = 0;
        while pos < bytes.len() {
            let b = bytes[pos];
            pos += 1;
            // Only the entering control belongs to SBCS and only the leaving control belongs to DBCS.
            if !dbcs && b == SO {
                dbcs = true;
                continue;
            }
            if dbcs && b == SI {
                dbcs = false;
                continue;
            }
            if dbcs {
                let Some(&b2) = bytes.get(pos) else {
                    out.push(0xfffd);
                    break;
                };
                pos += 1;
                // pair後半のSO/SIはdata。先頭では現在modeの制御だけを解釈する。
                append_code_point(&mut out, self.decode_dbcs_pair(b, b2).unwrap());
            } else {
                out.push(self.decode_byte(b) as u16);
            }
        }
        out
    }

    /// UTF16を符号化し、どのcodecでも一scalar（不正unitは各一つ）ごとに置換を数える。
    pub fn encode(&self, units: &[u16]) -> Encoded {
        if self.mode() == CodecMode::Sbcs {
            let mut result = Encoded {
                bytes: Vec::with_capacity(units.len()),
                substituted: 0,
            };
            for cp in code_points(units) {
                match self.sbcs_byte(cp) {
                    Some(b) => result.bytes.push(b),
                    None => {
                        result.bytes.push(0x3f);
                        result.substituted += 1;
                    }
                }
            }
            return result;
        }
        if let Kind::Pure { .. } = self.kind {
            let mut result = Encoded {
                bytes: Vec::new(),
                substituted: 0,
            };
            for cp in code_points(units) {
                let pair = self.encode_dbcs_char(cp).unwrap_or_else(|| {
                    result.substituted += 1;
                    0xfefe
                });
                result.bytes.extend_from_slice(&pair.to_be_bytes());
            }
            return result;
        }
        let mut result = Encoded {
            bytes: Vec::new(),
            substituted: 0,
        };
        let mut dbcs = false;
        for cp in code_points(units) {
            if let Some(b) = self.sbcs_byte(cp) {
                if dbcs {
                    result.bytes.push(SI);
                    dbcs = false;
                }
                result.bytes.push(b);
            } else if let Some(pair) = self.encode_dbcs_char(cp) {
                if !dbcs {
                    result.bytes.push(SO);
                    dbcs = true;
                }
                result.bytes.extend_from_slice(&pair.to_be_bytes());
            } else {
                if dbcs {
                    result.bytes.push(SI);
                    dbcs = false;
                }
                result.bytes.push(0x3f);
                result.substituted += 1;
            }
        }
        if dbcs {
            result.bytes.push(SI);
        }
        result
    }
}
