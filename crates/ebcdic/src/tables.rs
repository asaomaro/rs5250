//! Unicode由来の数値表。通知: licenses/Unicode-3.0.txt。
//! 参照: 原版tools/gen-tablesの方向flag。逆方向は別表であり逆引きから生成しない。

#[derive(Clone, Copy)]
pub(crate) struct Mapping(&'static [u8]);

impl Mapping {
    const fn new(data: &'static [u8]) -> Self {
        assert!(data.len().is_multiple_of(8));
        Self(data)
    }

    /// LEのrecordを境界内で読み、alignmentや実行機のendianに依存させない。
    pub(crate) fn get(self, key: u32) -> Option<u32> {
        let mut low = 0;
        let mut high = self.0.len() / 8;
        while low < high {
            let mid = low + (high - low) / 2;
            let offset = mid * 8;
            let stored = u32::from_le_bytes(self.0[offset..offset + 4].try_into().unwrap());
            match stored.cmp(&key) {
                std::cmp::Ordering::Less => low = mid + 1,
                std::cmp::Ordering::Greater => high = mid,
                std::cmp::Ordering::Equal => {
                    return Some(u32::from_le_bytes(
                        self.0[offset + 4..offset + 8].try_into().unwrap(),
                    ));
                }
            }
        }
        None
    }
}

pub(crate) struct SbcsTable {
    decode: &'static [u8; 512],
    pub(crate) encode: Mapping,
}

impl SbcsTable {
    /// 未定義位置もFFFDとして保持した固定256要素表を読む。
    pub(crate) fn decode(&self, byte: u8) -> u32 {
        let offset = usize::from(byte) * 2;
        u32::from(u16::from_le_bytes([
            self.decode[offset],
            self.decode[offset + 1],
        ]))
    }
}

pub(crate) struct DbcsTable {
    pub(crate) decode: Mapping,
    pub(crate) encode: Mapping,
}

macro_rules! sbcs {
    ($name:ident, $decode:literal, $encode:literal) => {
        pub(crate) static $name: SbcsTable = SbcsTable {
            decode: include_bytes!($decode),
            encode: Mapping::new(include_bytes!($encode)),
        };
    };
}
macro_rules! dbcs {
    ($name:ident, $decode:literal, $encode:literal) => {
        pub(crate) static $name: DbcsTable = DbcsTable {
            decode: Mapping::new(include_bytes!($decode)),
            encode: Mapping::new(include_bytes!($encode)),
        };
    };
}

sbcs!(
    SB37,
    "data/ibm37-sbcs-decode.bin",
    "data/ibm37-sbcs-encode.bin"
);
sbcs!(
    SB273,
    "data/ibm273-sbcs-decode.bin",
    "data/ibm273-sbcs-encode.bin"
);
sbcs!(
    SB930,
    "data/ibm930-sbcs-decode.bin",
    "data/ibm930-sbcs-encode.bin"
);
sbcs!(
    SB939,
    "data/ibm939-sbcs-decode.bin",
    "data/ibm939-sbcs-encode.bin"
);
sbcs!(
    SB1399,
    "data/ibm1399-sbcs-decode.bin",
    "data/ibm1399-sbcs-encode.bin"
);
dbcs!(
    DB930,
    "data/ibm930-dbcs-decode.bin",
    "data/ibm930-dbcs-encode.bin"
);
dbcs!(
    DB939,
    "data/ibm939-dbcs-decode.bin",
    "data/ibm939-dbcs-encode.bin"
);
dbcs!(
    DB1399,
    "data/ibm1399-dbcs-decode.bin",
    "data/ibm1399-dbcs-encode.bin"
);

pub(crate) const DECODE300: Mapping = Mapping::new(include_bytes!("data/ccsid300-decode-diff.bin"));
pub(crate) const ENCODE300: Mapping = Mapping::new(include_bytes!("data/ccsid300-encode-diff.bin"));

sbcs!(CP850, "data/cp850-decode.bin", "data/cp850-encode.bin");
sbcs!(CP437, "data/cp437-decode.bin", "data/cp437-encode.bin");
sbcs!(CP1252, "data/cp1252-decode.bin", "data/cp1252-encode.bin");
/// OEMの数値表を得る。819はISO8859_1の直接対応としてtext層で扱う。
pub(crate) fn text_table(ccsid: u32) -> Option<&'static SbcsTable> {
    match ccsid {
        850 => Some(&CP850),
        437 => Some(&CP437),
        1252 | 5348 => Some(&CP1252),
        _ => None,
    }
}

/// IBM MBCSのbyte長を含むkeyを使い、単byteとpairを曖昧にしない。
pub(crate) struct MbcsTable {
    pub(crate) decode: Mapping,
    pub(crate) encode: Mapping,
}

pub(crate) static IBM932: MbcsTable = MbcsTable {
    decode: Mapping::new(include_bytes!("data/ibm932-mbcs-decode.bin")),
    encode: Mapping::new(include_bytes!("data/ibm932-mbcs-encode.bin")),
};
pub(crate) static IBM943: MbcsTable = MbcsTable {
    decode: Mapping::new(include_bytes!("data/ibm943-mbcs-decode.bin")),
    encode: Mapping::new(include_bytes!("data/ibm943-mbcs-encode.bin")),
};

/// CCSIDごとのIBM表を選び、Microsoft/WHATWGの近似表へ丸めない。
pub(crate) fn mbcs_table(ccsid: u32) -> Option<&'static MbcsTable> {
    match ccsid {
        932 => Some(&IBM932),
        943 => Some(&IBM943),
        _ => None,
    }
}
