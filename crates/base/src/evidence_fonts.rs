//! 参照: 原版evidence-fonts.ts。画面と帳票の保存HTMLで同じ候補を使う。
//! 実際のfont導入を検出したり、外部資産を取得したりしない。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvidenceFont {
    pub id: &'static str,
    pub label: &'static str,
    pub stack: &'static str,
}

// 各候補の末尾を一つのliteralから組み立て、片方だけfallbackを変えることを避ける。
macro_rules! mono_stack {
    () => {
        r#"ui-monospace,"SFMono-Regular",Menlo,Consolas,"BIZ UDGothic","MS Gothic",monospace"#
    };
}
pub const STD_MONO_STACK: &str = mono_stack!();

macro_rules! font {
    ($id:literal, $label:literal, $families:literal) => {
        EvidenceFont {
            id: $id,
            label: $label,
            stack: concat!($families, ",", mono_stack!()),
        }
    };
}

pub const EVIDENCE_FONTS: &[EvidenceFont] = &[
    EvidenceFont {
        id: "system",
        label: "標準",
        stack: STD_MONO_STACK,
    },
    font!(
        "bizud",
        "BIZ UDゴシック",
        r#""BIZ UDGothic","BIZ UDPGothic""#
    ),
    font!("msgothic", "MS ゴシック", r#""MS Gothic","Osaka-Mono""#),
    font!(
        "hackgen",
        "白源 HackGen",
        r#""HackGen Console NF","HackGen35 Console NF","HackGen Console","HackGen""#
    ),
    font!(
        "udev",
        "UDEV Gothic",
        r#""UDEV Gothic NF","UDEV Gothic 35NF","UDEV Gothic""#
    ),
    font!(
        "plemol",
        "PlemolJP",
        r#""PlemolJP Console NF","PlemolJP Console","PlemolJP""#
    ),
    font!("cica", "Cica", r#""Cica""#),
];

/// 完全一致した候補の位置を返す。未知/未指定を先頭の標準へ戻す。
pub fn evidence_font_index(id: Option<&str>) -> usize {
    id.and_then(|id| EVIDENCE_FONTS.iter().position(|font| font.id == id))
        .unwrap_or(0)
}
