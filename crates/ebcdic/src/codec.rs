//! 参照: 原版codec.tsのSbcsCodec/DbcsCodec/codecForCcsid。
//! byte/pairの数値表とUTF16文字列を分け、D2の補助文字切詰めを持ち込まない。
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

    /// SO/SIを使う混在codecかを示す。
    pub fn is_dbcs(&self) -> bool {
        matches!(self.kind, Kind::Mixed { .. })
    }

    /// SBCS部分を1byte復号する。SO/SI状態は持ち越さない。
    pub fn decode_byte(&self, byte: u8) -> u32 {
        match self.kind {
            Kind::Sbcs(t) | Kind::Mixed { sbcs: t, .. } => t.decode(byte),
        }
    }

    /// DBCS pairを数値へ変換する。未知pairはFFFD、SBCS codecはNone。
    pub fn decode_dbcs_pair(&self, b1: u8, b2: u8) -> Option<u32> {
        let Kind::Mixed {
            dbcs, decode_300, ..
        } = self.kind
        else {
            return None;
        };
        let pair = u32::from(u16::from_be_bytes([b1, b2]));
        Some(
            (if decode_300 {
                tables::DECODE300.get(pair)
            } else {
                None
            })
            .or_else(|| dbcs.decode.get(pair))
            .unwrap_or(0xfffd),
        )
    }

    /// DBCS方向の表だけを調べる。SBCS優先の選択はencodeが担う。
    pub fn encode_dbcs_char(&self, cp: u32) -> Option<u16> {
        match self.kind {
            Kind::Sbcs(_) => None,
            Kind::Mixed { dbcs, .. } => {
                dbcs.encode.get(cp).map(|pair| u16::try_from(pair).unwrap())
            }
        }
    }

    /// 呼出しごとに状態を初期化して復号する。原版pure codecの寛容な不正入力処理を保持する。
    pub fn decode(&self, bytes: &[u8]) -> Vec<u16> {
        if let Kind::Sbcs(table) = self.kind {
            return bytes.iter().map(|b| table.decode(*b) as u16).collect();
        }
        let mut out = Vec::new();
        let mut dbcs = false;
        let mut pos = 0;
        while pos < bytes.len() {
            let b = bytes[pos];
            pos += 1;
            match b {
                SO => {
                    dbcs = true;
                    continue;
                }
                SI => {
                    dbcs = false;
                    continue;
                }
                _ => {}
            }
            if dbcs {
                let Some(&b2) = bytes.get(pos) else {
                    break;
                };
                pos += 1;
                // pair後半のSO/SIはdata。先頭位置でだけshiftを解釈する原版の契約。
                append_code_point(&mut out, self.decode_dbcs_pair(b, b2).unwrap());
            } else {
                out.push(self.decode_byte(b) as u16);
            }
        }
        out
    }

    /// 生UTF16を符号化する。SBCSはunit、混在DBCSはcode pointごとの置換を数える。
    pub fn encode(&self, units: &[u16]) -> Encoded {
        if let Kind::Sbcs(table) = self.kind {
            let mut result = Encoded {
                bytes: Vec::with_capacity(units.len()),
                substituted: 0,
            };
            for &unit in units {
                match table.encode.get(u32::from(unit)) {
                    Some(b) => result.bytes.push(b as u8),
                    None => {
                        result.bytes.push(0x3f);
                        result.substituted += 1;
                    }
                }
            }
            return result;
        }
        let Kind::Mixed { sbcs, .. } = self.kind else {
            unreachable!()
        };
        let mut result = Encoded {
            bytes: Vec::new(),
            substituted: 0,
        };
        let mut dbcs = false;
        for cp in code_points(units) {
            if let Some(b) = sbcs.encode.get(cp) {
                if dbcs {
                    result.bytes.push(SI);
                    dbcs = false;
                }
                result.bytes.push(b as u8);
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
