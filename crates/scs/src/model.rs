//! 原版packages/scs/src/scs.tsの本文型と、20261114-native-scs D3の印字履歴。
//! 本文extentと字形extentは別物であり、paintから本文を逆算しない。
use std::fmt;
use ts5250_ebcdic::CodecError;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogicalPage {
    pub rows: u32,
    pub cols: u32,
    pub lines: Vec<Vec<u16>>,
    pub raw: Option<Vec<Vec<Option<u8>>>>,
    pub shifts: Option<Vec<Vec<ShiftMark>>>,
    pub decor: Option<Vec<Option<RowDecor>>>,
    pub paint: Option<Vec<Option<PaintRow>>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftKind {
    So,
    Si,
}
#[derive(Debug, Clone, PartialEq)]
pub struct ShiftMark {
    pub col: f64,
    pub width: u8,
    pub kind: ShiftKind,
}
#[derive(Debug, Clone, PartialEq)]
pub struct OverGlyph {
    pub x: f64,
    pub text: Vec<u16>,
    pub scale: f64,
    pub raw: Option<u8>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleWeight {
    Thin,
    Bold,
    Pair,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleStyle {
    pub dotted: bool,
    pub weight: RuleWeight,
}
#[derive(Debug, Clone, PartialEq)]
pub struct HRule {
    pub x1: f64,
    pub x2: f64,
    pub style: RuleStyle,
}
#[derive(Debug, Clone, PartialEq)]
pub struct VRule {
    pub x: f64,
    pub style: RuleStyle,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RowDecor {
    pub glyphs: Option<Vec<OverGlyph>>,
    pub h: Option<Vec<HRule>>,
    pub v: Option<Vec<VRule>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphColumns {
    Sbcs1,
    Dbcs2,
}
impl GlyphColumns {
    /// 印字経路で確定した基礎占有幅。Unicodeの幅から再推測しない。
    pub fn as_u8(self) -> u8 {
        match self {
            Self::Sbcs1 => 1,
            Self::Dbcs2 => 2,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontScale {
    Half,
    Normal,
    Double,
}
impl FontScale {
    /// SCSの倍率を正確な2進浮動小数へ変換する。
    pub fn as_f64(self) -> f64 {
        match self {
            Self::Half => 0.5,
            Self::Normal => 1.0,
            Self::Double => 2.0,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalOrigin {
    Baseline,
    FontTop,
}
#[derive(Debug, Clone, PartialEq)]
pub struct PaintGlyph {
    pub x: f64,
    pub text: Vec<u16>,
    pub raw: Option<u8>,
    pub columns: GlyphColumns,
    pub scale_x: FontScale,
    pub scale_y: FontScale,
    pub origin: VerticalOrigin,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PaintRow {
    pub glyphs: Vec<PaintGlyph>,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PaintExtent {
    /// 字形の右端。本文colsとは独立で、32767へ切り詰めない。
    pub right: f64,
    /// paintの各行に対応する最大縦倍率。None/空行は1。
    /// rendererが行baseline/font-topとfont寸法を合わせて垂直layout extentを求める入力。
    /// この倍率だけをpixel高さとみなさず、通常行の高さも呼出側で確保する。
    pub row_scales: Vec<f64>,
}

/// 新paintだけを検証してextentを得る。legacyの数値域や本文型は修復しない。
/// 呼出側は入力の行数/字数予算を先に検査し、出力Vecを確保する前の境界を所有する。
pub fn paint_extent(page: &LogicalPage) -> Result<PaintExtent, ScsError> {
    let Some(rows) = &page.paint else {
        return Ok(PaintExtent::default());
    };
    if rows.len() > page.rows as usize || rows.len() > page.lines.len() {
        return Err(ScsError::InvalidPaint {
            reason: "paint row outside page",
        });
    }
    // 全値を検証してから出力を確保し、不正な末尾で大きな中間Vecを作らない。
    for row in rows.iter().flatten() {
        for glyph in &row.glyphs {
            let text_ok = match glyph.text.as_slice() {
                [_] => true,
                [hi, lo] => (0xd800..=0xdbff).contains(hi) && (0xdc00..=0xdfff).contains(lo),
                _ => false,
            };
            if !glyph.x.is_finite()
                || glyph.x < 0.0
                || !text_ok
                || (glyph.columns == GlyphColumns::Dbcs2 && glyph.raw.is_some())
                || (glyph.origin == VerticalOrigin::FontTop) != (glyph.scale_y == FontScale::Double)
            {
                return Err(ScsError::InvalidPaint {
                    reason: "invalid paint glyph",
                });
            }
        }
    }
    let mut extent = PaintExtent {
        right: 0.0,
        row_scales: Vec::with_capacity(rows.len()),
    };
    for row in rows {
        let mut scale = 0.0_f64;
        if let Some(row) = row {
            for glyph in &row.glyphs {
                extent.right = extent
                    .right
                    .max(glyph.x + f64::from(glyph.columns.as_u8()) * glyph.scale_x.as_f64());
                scale = scale.max(glyph.scale_y.as_f64());
            }
        }
        extent
            .row_scales
            .push(if scale == 0.0 { 1.0 } else { scale });
    }
    Ok(extent)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Resource {
    InputBytes,
    Pages,
    MaterializedCells,
    RecordedGlyphs,
    DecorRecords,
    RowSlots,
    OutputTextUnits,
    HtmlUnits,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScsError {
    Codec(CodecError),
    LimitExceeded { resource: Resource, limit: usize },
    InvalidPaint { reason: &'static str },
}
impl From<CodecError> for ScsError {
    fn from(error: CodecError) -> Self {
        Self::Codec(error)
    }
}
impl fmt::Display for ScsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Codec(error) => error.fmt(f),
            Self::LimitExceeded { resource, limit } => {
                write!(f, "SCS {resource:?} limit exceeded ({limit})")
            }
            Self::InvalidPaint { reason } => write!(f, "invalid SCS paint: {reason}"),
        }
    }
}
impl std::error::Error for ScsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Codec(error) => Some(error),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScsLimits {
    pub max_input_bytes: usize,
    pub max_pages: usize,
    pub max_materialized_cells: usize,
    pub max_recorded_glyphs: usize,
    pub max_decor_records: usize,
    pub max_row_slots: usize,
    pub max_output_text_units: usize,
    pub max_html_units: usize,
}
impl Default for ScsLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 64 * 1024 * 1024,
            max_pages: 4096,
            max_materialized_cells: 4194304,
            max_recorded_glyphs: 1048576,
            max_decor_records: 1048576,
            max_row_slots: 262144,
            max_output_text_units: 16777216,
            max_html_units: 33554432,
        }
    }
}
impl ScsLimits {
    pub(crate) fn limit(self, resource: Resource) -> usize {
        match resource {
            Resource::InputBytes => self.max_input_bytes,
            Resource::Pages => self.max_pages,
            Resource::MaterializedCells => self.max_materialized_cells,
            Resource::RecordedGlyphs => self.max_recorded_glyphs,
            Resource::DecorRecords => self.max_decor_records,
            Resource::RowSlots => self.max_row_slots,
            Resource::OutputTextUnits => self.max_output_text_units,
            Resource::HtmlUnits => self.max_html_units,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;
    fn glyph() -> PaintGlyph {
        PaintGlyph {
            x: 32766.0,
            text: vec![0xd83d, 0xde00],
            raw: None,
            columns: GlyphColumns::Dbcs2,
            scale_x: FontScale::Double,
            scale_y: FontScale::Double,
            origin: VerticalOrigin::FontTop,
        }
    }
    fn page(glyph: PaintGlyph) -> LogicalPage {
        LogicalPage {
            rows: 2,
            cols: 1,
            lines: vec![vec![], vec![]],
            paint: Some(vec![
                Some(PaintRow {
                    glyphs: vec![glyph],
                }),
                None,
            ]),
            ..LogicalPage::default()
        }
    }
    #[test]
    fn paint_extent_preserves_base_width_raw_units_and_optional_rows() {
        let mut page = page(glyph());
        let extent = paint_extent(&page).unwrap();
        assert_eq!(extent.right, 32770.0);
        assert_eq!(extent.row_scales, [2.0, 1.0]);
        assert_eq!(page.cols, 1);
        let glyph = &mut page.paint.as_mut().unwrap()[0].as_mut().unwrap().glyphs[0];
        glyph.text = vec![0xd800];
        glyph.columns = GlyphColumns::Sbcs1;
        glyph.raw = Some(129);
        glyph.scale_y = FontScale::Half;
        glyph.origin = VerticalOrigin::Baseline;
        assert_eq!(paint_extent(&page).unwrap().row_scales, [0.5, 1.0]);
        page.paint = None;
        assert_eq!(paint_extent(&page).unwrap(), PaintExtent::default());
        // 公開旧値のNaN/Infやraw未指定/空配列は、新paintの制約へ巻き込まない。
        page.decor = Some(vec![Some(RowDecor {
            glyphs: Some(vec![OverGlyph {
                x: f64::NAN,
                text: vec![0xdc00],
                scale: f64::INFINITY,
                raw: None,
            }]),
            h: Some(vec![]),
            v: None,
        })]);
        assert!(paint_extent(&page).is_ok());
        let mut empty = LogicalPage::default();
        let original = empty.clone();
        empty.raw = Some(vec![]);
        assert_ne!(empty, original);
        empty.raw = None;
        empty.paint = Some(vec![]);
        assert_ne!(empty, original);
        assert_eq!(paint_extent(&empty).unwrap(), PaintExtent::default());
        for scale in [FontScale::Half, FontScale::Normal, FontScale::Double] {
            assert!(scale.as_f64() > 0.0);
        }
    }
    #[test]
    fn invalid_paint_is_rejected_without_repairing_legacy_values() {
        for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.5] {
            let mut g = glyph();
            g.x = x;
            assert!(matches!(
                paint_extent(&page(g)),
                Err(ScsError::InvalidPaint { .. })
            ));
        }
        for text in [
            vec![],
            vec![65, 66],
            vec![0xd800, 65],
            vec![0xdc00, 0xd800],
            vec![0xd800, 0xdc00, 65],
        ] {
            let mut g = glyph();
            g.text = text;
            assert!(paint_extent(&page(g)).is_err());
        }
        let mut g = glyph();
        g.raw = Some(1);
        assert!(paint_extent(&page(g)).is_err());
        let mut g = glyph();
        g.origin = VerticalOrigin::Baseline;
        assert!(paint_extent(&page(g)).is_err());
        let mut p = page(glyph());
        p.rows = 1;
        assert!(paint_extent(&p).is_err());
        p.rows = 2;
        p.lines.truncate(1);
        assert!(paint_extent(&p).is_err());
        let mut g = glyph();
        g.x = -0.0;
        assert!(paint_extent(&page(g)).is_ok());
    }
    #[test]
    fn codec_error_keeps_cause_and_default_limits_match_the_contract() {
        let source = ts5250_ebcdic::codec_for_ccsid(0).unwrap_err();
        let error = ScsError::from(source);
        assert_eq!(
            error.source().unwrap().downcast_ref::<CodecError>(),
            Some(&source)
        );
        assert_eq!(error.to_string(), source.to_string());
        let limits = ScsLimits::default();
        assert_eq!(
            [
                limits.max_input_bytes,
                limits.max_pages,
                limits.max_materialized_cells,
                limits.max_recorded_glyphs,
                limits.max_decor_records,
                limits.max_row_slots,
                limits.max_output_text_units,
                limits.max_html_units
            ],
            [
                67108864, 4096, 4194304, 1048576, 1048576, 262144, 16777216, 33554432
            ]
        );
        assert!(
            ScsError::InvalidPaint {
                reason: "synthetic"
            }
            .source()
            .is_none()
        );
    }
}
