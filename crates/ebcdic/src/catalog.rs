//! 参照: 原版ccsid-catalog.ts。選択候補であり、変換できるCCSID集合全体ではない。
//! 表やcodecを参照せず、選択肢の利用者に変換データを要求しない。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Nel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CcsidDescriptor {
    pub ccsid: u32,
    pub label: &'static str,
    pub writable: bool,
}

pub const TEXT_CCSIDS: &[CcsidDescriptor] = &[
    CcsidDescriptor {
        ccsid: 1208,
        label: "1208 (UTF-8)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 819,
        label: "819 (ISO 8859-1)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 850,
        label: "850 (PC 多言語ラテン 1)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 1200,
        label: "1200 (UTF-16BE)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 37,
        label: "37 (EBCDIC 英語)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 273,
        label: "273 (EBCDIC ドイツ語)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 1399,
        label: "1399 (EBCDIC 日本語・混在)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 5035,
        label: "5035 (EBCDIC 日本語・混在)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 939,
        label: "939 (EBCDIC 日本語・英小文字)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 930,
        label: "930 (EBCDIC 日本語・カタカナ)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 1252,
        label: "1252 (Windows-1252)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 437,
        label: "437 (PC US)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 932,
        label: "932 (IBM 日本語 Shift_JIS)",
        writable: true,
    },
    CcsidDescriptor {
        ccsid: 943,
        label: "943 (IBM 日本語 Shift_JIS)",
        writable: true,
    },
];

/// 候補の表示名を返し、候補外の番号は意味を推測せずそのまま表示する。
pub fn ccsid_label(ccsid: u32) -> String {
    TEXT_CCSIDS
        .iter()
        .find(|entry| entry.ccsid == ccsid)
        .map_or_else(|| format!("CCSID {ccsid}"), |entry| entry.label.to_owned())
}
