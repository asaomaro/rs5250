//! SCSの本文・印字履歴の共有型。I/Oや利用者設定は呼出側が所有する。
mod decoder;
pub mod model;
pub mod report_line;
pub use decoder::{ScsDecoder, WarningSink};
mod budget;
// textのHTML escape/数値補間はT5 rendererで使用するためprivateのまま保持する。
#[allow(dead_code)]
mod text;

pub use report_line::{
    GlyphView, ReportSeg, RuleLineStyle, RuleLook, SbcsReading, displayable_char, line_has_alt,
    over_glyph_view, report_line_segs, rule_look,
};
