//! Native SCS本文と印字履歴。文字はString/char、座標は物理columns（20261115-native-fresh-install D11）。
//! 本文extentと字形extentは別物であり、paintから本文を逆算しない。
use std::fmt;
use ts5250_ebcdic::CodecError;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogicalPage {
    pub rows: u32,
    pub cols: u32,
    pub lines: Vec<String>,
    /// SBCS byte per semantic Unicode scalar; never a UTF8 offset or physical column index.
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
    pub text: char,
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

/// Native paintの幾何を検査し、本文とは独立のextentを得る。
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
            if !glyph.x.is_finite()
                || glyph.x < 0.0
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
    OutputTextBytes,
    HtmlBytes,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScsError {
    Codec(CodecError),
    LimitExceeded { resource: Resource, limit: usize },
    InvalidModel { reason: &'static str },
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
            Self::InvalidModel { reason } => write!(f, "invalid SCS model: {reason}"),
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
    pub max_output_text_bytes: usize,
    pub max_html_bytes: usize,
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
            max_output_text_bytes: 16777216,
            max_html_bytes: 33554432,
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
            Resource::OutputTextBytes => self.max_output_text_bytes,
            Resource::HtmlBytes => self.max_html_bytes,
        }
    }
}
