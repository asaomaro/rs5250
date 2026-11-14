//! SCSの本文・印字履歴の共有型。I/Oや利用者設定は呼出側が所有する。
mod decoder;
pub mod model;
pub mod report_line;
pub mod spool_html;
pub use decoder::{ScsDecoder, WarningSink};
mod budget;
mod text;

pub use report_line::{
    GlyphView, ReportSeg, RuleLineStyle, RuleLook, SbcsReading, displayable_char, line_has_alt,
    over_glyph_view, report_line_segs, rule_look,
};

pub use spool_html::{
    ShiftMarkView, SpoolHtmlMeta, SpoolHtmlStyle, SpoolSbcsToggle, render_spool_html,
    render_spool_html_with_limits,
};
