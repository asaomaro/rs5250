//! 原版packages/scs/src/spool-html.tsのCSS入力/ラベル方式を引き継ぐ自己完結帳票。
//! 本文は検索/コピーの値、paintは字形の唯一の描画経路（20261114-native-scs D3/D9/D11）。
use crate::budget::Budget;
use crate::model::*;
use crate::report_line::{self, ReportSeg, RuleLineStyle, SbcsReading};
use crate::text::{escaped_len, number};
use ts5250_base::evidence_fonts::EVIDENCE_FONTS;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpoolHtmlMeta {
    pub captured_at: Option<String>,
    pub session_id: Option<String>,
    pub host: Option<String>,
    pub spool_id: Option<String>,
    pub title: Option<String>,
    pub note: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftMarkView {
    None,
    Dim,
    Strong,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpoolSbcsToggle {
    pub host: SbcsReading,
    pub initial: Option<SbcsReading>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpoolHtmlStyle {
    pub shift_marks: Option<ShiftMarkView>,
    pub sbcs: Option<SpoolSbcsToggle>,
    pub font: Option<String>,
}
struct Writer {
    out: String,
    budget: Budget,
}
impl Writer {
    /// 全UTF8 appendの増分を確保前に検査する。
    fn push(&mut self, text: &str) -> Result<(), ScsError> {
        self.budget.charge(Resource::HtmlBytes, text.len())?;
        self.out.push_str(text);
        Ok(())
    }
    /// Escape後の全byte数を先行検査し、部分escapeの大確保をしない。
    fn esc(&mut self, text: &str) -> Result<(), ScsError> {
        let length = escaped_len(text).ok_or(ScsError::LimitExceeded {
            resource: Resource::HtmlBytes,
            limit: self.budget.limit(Resource::HtmlBytes),
        })?;
        self.budget.ensure(Resource::HtmlBytes, length)?;
        for ch in text.chars() {
            let mut utf8 = [0; 4];
            self.push(match ch {
                '&' => "&amp;",
                '<' => "&lt;",
                '>' => "&gt;",
                '"' => "&quot;",
                '\'' => "&#39;",
                _ => ch.encode_utf8(&mut utf8),
            })?;
        }
        Ok(())
    }
}
/// 外部資産/時計/JSを使わず、指定値だけからUTF8 HTMLを作る。
pub fn render_spool_html(
    pages: &[LogicalPage],
    meta: &SpoolHtmlMeta,
    style: &SpoolHtmlStyle,
) -> Result<String, ScsError> {
    render_spool_html_with_limits(pages, meta, style, ScsLimits::default())
}
/// 描画入力と出力へ独立した1render全体の累積予算を適用する。
pub fn render_spool_html_with_limits(
    pages: &[LogicalPage],
    meta: &SpoolHtmlMeta,
    style: &SpoolHtmlStyle,
    limits: ScsLimits,
) -> Result<String, ScsError> {
    let mut w = Writer {
        out: String::new(),
        budget: Budget::new(limits),
    };
    let original_page_count = pages.len();
    let placeholder = LogicalPage {
        rows: 1,
        cols: 1,
        lines: vec![String::new()],
        ..LogicalPage::default()
    };
    let pages = if pages.is_empty() {
        std::slice::from_ref(&placeholder)
    } else {
        pages
    };
    w.budget.charge(Resource::Pages, pages.len())?;
    preflight(&mut w, pages)?;
    let title = meta.title.as_deref().unwrap_or("5250 スプール");
    let alt = style.sbcs.map(|s| other(s.host));
    let reading = if let Some(alt) = alt {
        has_alt(pages, alt)
    } else {
        false
    };
    let shifts = pages
        .iter()
        .any(|p| p.shifts.iter().flatten().any(|r| !r.is_empty()));
    let font = style
        .font
        .as_ref()
        .and_then(|id| EVIDENCE_FONTS.iter().position(|f| f.id == id.as_str()))
        .unwrap_or(0);
    w.push("<!DOCTYPE html><html lang=\"ja\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>")?;
    w.esc(title)?;
    w.push("</title><style>")?;
    w.push(include_str!("../assets/spool.css"))?;
    css(&mut w, pages.len())?;
    w.push("</style></head><body><input class=\"tg\" type=\"checkbox\" id=\"t\">")?;
    for i in 0..EVIDENCE_FONTS.len() {
        w.push(&format!(
            "<input class=\"tg\" type=\"radio\" name=\"g\" id=\"g{i}\"{}>",
            if i == font { " checked" } else { "" }
        ))?;
    }
    for i in 0..pages.len() {
        w.push(&format!(
            "<input class=\"tg\" type=\"radio\" name=\"pg\" id=\"pg{i}\"{}>",
            if i == 0 { " checked" } else { "" }
        ))?;
    }
    if shifts {
        let current = match style.shift_marks.unwrap_or(ShiftMarkView::None) {
            ShiftMarkView::None => 0,
            ShiftMarkView::Dim => 1,
            ShiftMarkView::Strong => 2,
        };
        for i in 0..3 {
            w.push(&format!(
                "<input class=\"tg\" type=\"radio\" name=\"s\" id=\"s{i}\"{}>",
                if i == current { " checked" } else { "" }
            ))?;
        }
    }
    if reading {
        let s = style.sbcs.unwrap();
        w.push(&format!(
            "<input class=\"tg\" type=\"checkbox\" id=\"k\"{}>",
            if s.initial.unwrap_or(s.host) != s.host {
                " checked"
            } else {
                ""
            }
        ))?;
    }
    w.push("<div class=\"page\"><header><h1>")?;
    w.esc(title)?;
    w.push("</h1>")?;
    toggle(&mut w, "t", "☀ 通常", "🌙 ダーク", "theme", "")?;
    if shifts {
        for (i, label) in ["非表示", "薄目", "濃目"].iter().enumerate() {
            w.push(&format!("<label class=\"btn sw\" for=\"s{}\">SO/SI <span class=\"tv sosi\">{label}</span></label>",(i+1)%3))?;
        }
    }
    if reading {
        let host = style.sbcs.unwrap().host;
        toggle(
            &mut w,
            "k",
            reading_label(host),
            reading_label(other(host)),
            "kana",
            "表示コード: ",
        )?;
    }
    for (i, font) in EVIDENCE_FONTS.iter().enumerate() {
        w.push(&format!(
            "<label class=\"btn fw\" for=\"g{}\">フォント: ",
            (i + 1) % EVIDENCE_FONTS.len()
        ))?;
        w.esc(font.label)?;
        w.push("</label>")?;
    }
    w.push("</header><dl class=\"meta\">")?;
    for (label, value) in [
        ("取得日時", &meta.captured_at),
        ("セッション", &meta.session_id),
        ("接続先", &meta.host),
        ("スプール", &meta.spool_id),
    ] {
        if let Some(value) = value.as_ref().filter(|v| !v.is_empty()) {
            meta_row(&mut w, label, value)?;
        }
    }
    // 空入力の表示placeholderは1枚だが、元のページ数は0として記録する。
    let count = original_page_count;
    meta_row(&mut w, "ページ数", &count.to_string())?;
    if let Some(note) = meta.note.as_ref().filter(|v| !v.is_empty()) {
        meta_row(&mut w, "注記", note)?;
    }
    w.push("</dl><div class=\"nav\">")?;
    for i in 0..pages.len() {
        w.push(&format!(
            "<label class=\"btn jump\" for=\"pg{i}\">{}</label>",
            i + 1
        ))?;
    }
    w.push("</div>")?;
    let max_cols = pages.iter().map(|p| p.cols).max().unwrap_or(0);
    for (i, page) in pages.iter().enumerate() {
        figure(
            &mut w,
            page,
            i,
            pages.len(),
            max_cols,
            if reading { alt } else { None },
        )?;
    }
    w.push("</div></body></html>")?;
    Ok(w.out)
}
/// 記録数/行extentを走査前に課金し、rendererが無制限の中間cloneを作らないようにする。
fn preflight(w: &mut Writer, pages: &[LogicalPage]) -> Result<(), ScsError> {
    for p in pages {
        let rows = [
            p.lines.len(),
            p.raw.as_ref().map_or(0, Vec::len),
            p.shifts.as_ref().map_or(0, Vec::len),
            p.decor.as_ref().map_or(0, Vec::len),
            p.paint.as_ref().map_or(0, Vec::len),
        ]
        .into_iter()
        .max()
        .unwrap();
        w.budget.charge(Resource::RowSlots, rows)?;
        if let Some(raw) = &p.raw
            && (raw.len() != p.lines.len()
                || raw
                    .iter()
                    .zip(&p.lines)
                    .any(|(raw, line)| raw.len() != line.chars().count()))
        {
            return Err(ScsError::InvalidModel {
                reason: "semantic raw must match row and Unicode scalar counts",
            });
        }
        for marks in p.shifts.iter().flatten() {
            w.budget.charge(Resource::DecorRecords, marks.len())?;
            for mark in marks {
                finite(mark.col)?;
            }
        }
        for decor in p.decor.iter().flatten().flatten() {
            w.budget.charge(Resource::DecorRecords, 1)?;
            for rules in [
                &decor.h.as_ref().map_or(0, Vec::len),
                &decor.v.as_ref().map_or(0, Vec::len),
            ] {
                w.budget.charge(Resource::DecorRecords, *rules)?;
            }
            for rule in decor.h.iter().flatten() {
                finite(rule.x1)?;
                finite(rule.x2)?;
                finite(rule.x2 - rule.x1)?;
            }
            for rule in decor.v.iter().flatten() {
                finite(rule.x)?;
            }
        }
        for line in &p.lines {
            w.budget.charge(Resource::OutputTextBytes, line.len())?;
        }
        for row in p.paint.iter().flatten().flatten() {
            w.budget
                .charge(Resource::RecordedGlyphs, row.glyphs.len())?;
            for glyph in &row.glyphs {
                w.budget
                    .charge(Resource::OutputTextBytes, glyph.text.len_utf8())?;
            }
        }
        paint_extent(p)?;
    }
    Ok(())
}
/// Signed罫線を許容しつつNaN/Infや演算overflowはHTMLへ渡さない。
fn finite(value: f64) -> Result<(), ScsError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(ScsError::InvalidPaint {
            reason: "non-finite drawing number",
        })
    }
}
/// 通常本文とpaintのどちらにもraw-only読替えがあり得る。
fn has_alt(pages: &[LogicalPage], alt: SbcsReading) -> bool {
    pages.iter().any(|p| {
        p.lines.iter().enumerate().any(|(r, line)| {
            report_line::line_has_alt(
                line,
                p.raw.as_ref().and_then(|v| v.get(r)).map(Vec::as_slice),
                alt,
            ) || p
                .paint
                .as_ref()
                .and_then(|rows| rows.get(r))
                .and_then(Option::as_ref)
                .is_some_and(|row| {
                    row.glyphs.iter().any(|g| {
                        g.columns == GlyphColumns::Sbcs1
                            && g.raw.is_some_and(|b| {
                                report_line::recode(b, alt) != report_line::displayable_char(g.text)
                            })
                    })
                })
        })
    })
}
/// 読みの反転は本文とglyphの両方で同じ組を使う。
fn other(reading: SbcsReading) -> SbcsReading {
    match reading {
        SbcsReading::Kana => SbcsReading::Latin,
        SbcsReading::Latin => SbcsReading::Kana,
    }
}
/// 原版の利用者向け名称を一箇所に保持する。
fn reading_label(reading: SbcsReading) -> &'static str {
    match reading {
        SbcsReading::Kana => "カナ",
        SbcsReading::Latin => "英",
    }
}
/// inputは本文より前の兄弟とし、JS無しで状態を切り替える。
fn css(w: &mut Writer, pages: usize) -> Result<(), ScsError> {
    for (i, font) in EVIDENCE_FONTS.iter().enumerate() {
        w.push(&format!("#g{i}:checked ~ .page .sheet{{--sheet-mono:{}}}\n#g{i}:checked ~ .page label[for=g{}]{{display:inline-flex}}\n",font.stack,(i+1)%EVIDENCE_FONTS.len()))?;
        focus(
            w,
            &format!("g{i}"),
            &format!("g{}", (i + 1) % EVIDENCE_FONTS.len()),
        )?;
    }
    focus(w, "t", "t")?;
    focus(w, "k", "k")?;
    for i in 0..3 {
        focus(w, &format!("s{i}"), &format!("s{}", (i + 1) % 3))?;
    }
    for i in 0..pages {
        w.push(&format!("#pg{i}:checked ~ .page figure.pg[data-page=\"{}\"]{{display:block}}\n#pg{i}:checked ~ .page label[for=pg{i}]{{outline:2px solid var(--fg)}}",i+1))?;
        focus(w, &format!("pg{i}"), &format!("pg{i}"))?;
    }
    Ok(())
}
/// cyclic操作は次候補の可視labelへ示す。GTKのradio矢印はfocus-visibleが落ちるためfocusも使う（D22）。
fn focus(w: &mut Writer, input: &str, label: &str) -> Result<(), ScsError> {
    w.push(&format!("#{input}:focus-visible ~ .page label[for={label}],#{input}:focus ~ .page label[for={label}]{{outline:2px solid var(--fg);outline-offset:2px}}"))
}
/// 2値操作の両文言を保持し、CSSで現在の片方だけを表示する。
fn toggle(
    w: &mut Writer,
    id: &str,
    off: &str,
    on: &str,
    kind: &str,
    prefix: &str,
) -> Result<(), ScsError> {
    w.push(&format!("<label class=\"btn\" for=\"{id}\">{prefix}<span class=\"st-off tv {kind}\">{off}</span><span class=\"st-on tv {kind}\">{on}</span></label>"))
}
/// metadataは空値を呼出側で除き、本文/属性と同じescapeへ通す。
fn meta_row(w: &mut Writer, label: &str, value: &str) -> Result<(), ScsError> {
    w.push(&format!("<dt>{label}</dt><dd>"))?;
    w.esc(value)?;
    w.push("</dd>")
}
/// 本文の格子幅とpaint右端を別に計算し、font追従する余白をlayoutへ確保する。
fn figure(
    w: &mut Writer,
    p: &LogicalPage,
    index: usize,
    total: usize,
    max_cols: u32,
    alt: Option<SbcsReading>,
) -> Result<(), ScsError> {
    let cols = if p.rows == 0 { max_cols } else { p.cols };
    let extent = paint_extent(p)?;
    let width = f64::from(cols).max(extent.right);
    w.push(&format!("<figure class=\"pg\" data-page=\"{}\"><figcaption>{} / {total}　·　{} 行 × {cols} 桁</figcaption><div class=\"paper\"><div class=\"sheet\" style=\"width:calc({}ch + 2em);min-height:calc({} * 1.35em + 3em)\">",index+1,index+1,p.rows,number(width),p.lines.len()))?;
    for (r, line) in p.lines.iter().enumerate() {
        w.push("<div class=\"ln\">")?;
        let paint = p
            .paint
            .as_ref()
            .and_then(|v| v.get(r))
            .and_then(Option::as_ref);
        let decor = p
            .decor
            .as_ref()
            .and_then(|v| v.get(r))
            .and_then(Option::as_ref);
        if let Some(row) = paint {
            for glyph in &row.glyphs {
                paint_glyph(w, glyph, alt)?;
            }
            w.push("<span class=\"semantic\">")?;
            body(
                w,
                line,
                p.raw
                    .as_ref()
                    .and_then(|v| v.get(r))
                    .map_or(&[], Vec::as_slice),
                alt,
            )?;
            w.push("</span>")?;
        } else {
            body(
                w,
                line,
                p.raw
                    .as_ref()
                    .and_then(|v| v.get(r))
                    .map_or(&[], Vec::as_slice),
                alt,
            )?;
        }
        if let Some(marks) = p.shifts.as_ref().and_then(|v| v.get(r)) {
            for mark in marks {
                shift(w, mark)?;
            }
        }
        if let Some(decor) = decor {
            rules(w, decor)?;
        }
        w.push("</div>")?;
    }
    w.push("</div></div></figure>")
}
/// 長い行も小さなcodepoint単位の既存report結果で測り、全行cloneの前に実出力量を検査する。
fn measure_body(
    w: &Writer,
    line: &str,
    raw: &[Option<u8>],
    alt: Option<SbcsReading>,
) -> Result<(), ScsError> {
    let mut count = 0;
    let mut active = None;
    for (ch, alternate, wide) in report_line::characters(line, raw, alt) {
        let mut utf8 = [0; 4];
        let amount = if wide {
            active = None;
            "<span class=\"w\"></span>".len() + escaped_len(ch.encode_utf8(&mut utf8)).unwrap()
        } else {
            let diff = alternate.is_some();
            let wrapper = if active != Some(diff) && diff {
                "<span class=\"va\"></span><span class=\"vb\"></span>".len()
            } else {
                0
            };
            active = Some(diff);
            wrapper
                + escaped_len(ch.encode_utf8(&mut utf8)).unwrap()
                + alternate.map_or(0, |ch| escaped_len(ch.encode_utf8(&mut utf8)).unwrap())
        };
        count = w.budget.sum(Resource::HtmlBytes, count, amount)?;
    }
    Ok(())
}
/// report-lineと同じsegmentationを使い、本文の選択/検索文字列を維持する。
fn body(
    w: &mut Writer,
    line: &str,
    raw: &[Option<u8>],
    alt: Option<SbcsReading>,
) -> Result<(), ScsError> {
    measure_body(w, line, raw, alt)?;
    for segment in report_line::report_line_segs(line, raw, alt) {
        match segment {
            ReportSeg::Wide { text } => {
                w.push("<span class=\"w\">")?;
                w.esc(&text)?;
                w.push("</span>")?;
            }
            ReportSeg::Text {
                text,
                alt: Some(alt),
            } => {
                w.push("<span class=\"va\">")?;
                w.esc(&text)?;
                w.push("</span><span class=\"vb\">")?;
                w.esc(&alt)?;
                w.push("</span>")?;
            }
            ReportSeg::Text { text, alt: None } => w.esc(&text)?,
        }
    }
    Ok(())
}
/// 0幅anchorとstream columnsで字形を置き、semantic本文と二重に見せない。
fn paint_glyph(w: &mut Writer, g: &PaintGlyph, alt: Option<SbcsReading>) -> Result<(), ScsError> {
    let text = report_line::displayable_char(g.text);
    let alternate = match (g.columns, g.raw, alt) {
        (GlyphColumns::Sbcs1, Some(byte), Some(reading)) => {
            Some(report_line::recode(byte, reading)).filter(|other| *other != text)
        }
        _ => None,
    };
    let first_class = alternate.map(|_| "va");
    for (class, text) in
        std::iter::once((first_class, text)).chain(alternate.map(|text| (Some("vb"), text)))
    {
        let top = g.origin == VerticalOrigin::FontTop;
        w.push(&format!("<span class=\"paint-anchor{}{}\" aria-hidden=\"true\" style=\"left:{}ch\"><svg xmlns=\"http://www.w3.org/2000/svg\" style=\"width:{}ch\"><g transform=\"scale({},{})\"><text x=\"50%\" y=\"0\" text-anchor=\"middle\" dominant-baseline=\"{}\">",if top{" top"}else{""},class.map_or(String::new(),|s|format!(" {s}")),number(g.x),g.columns.as_u8(),number(g.scale_x.as_f64()),number(g.scale_y.as_f64()),if top{"text-before-edge"}else{"alphabetic"}))?;
        let mut utf8 = [0; 4];
        w.esc(text.encode_utf8(&mut utf8))?;
        w.push("</text></g></svg></span>")?;
    }
    Ok(())
}
/// 罫線は字形の後ろへ重ね、コピーする印字文字へ混ぜない。
fn rules(w: &mut Writer, d: &RowDecor) -> Result<(), ScsError> {
    for r in d.h.iter().flatten() {
        let look = report_line::rule_look(&r.style);
        w.push(&format!("<span class=\"hr\" style=\"left:{}ch;width:{}ch;border-bottom:{}px {} currentColor\"></span>",number(r.x1),number(r.x2-r.x1),look.px,rule_style(look.style)))?;
    }
    for r in d.v.iter().flatten() {
        let look = report_line::rule_look(&r.style);
        w.push(&format!(
            "<span class=\"vr\" style=\"left:{}ch;border-left:{}px {} currentColor\"></span>",
            number(r.x),
            look.px,
            rule_style(look.style)
        ))?;
    }
    Ok(())
}
/// CSS名は閉じたenumからだけ生成し、外部文字をstyleへ混ぜない。
fn rule_style(style: RuleLineStyle) -> &'static str {
    match style {
        RuleLineStyle::Solid => "solid",
        RuleLineStyle::Dotted => "dotted",
        RuleLineStyle::Double => "double",
    }
}
/// SO/SIは重ねるだけで本文flowの幅を変えない。
fn shift(w: &mut Writer, m: &ShiftMark) -> Result<(), ScsError> {
    w.push(&format!(
        "<span class=\"so\" style=\"left:{}ch",
        number(m.col - 1.0)
    ))?;
    if m.width > 0 {
        w.push(&format!(";margin-left:0;width:{}ch", m.width))?;
    }
    w.push(if m.kind == ShiftKind::So {
        "\">{</span>"
    } else {
        "\">}</span>"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn body_expansion_is_rejected_before_segment_or_output_storage() {
        let mut writer = Writer {
            out: String::new(),
            budget: Budget::new(ScsLimits {
                max_html_bytes: 4096,
                ..ScsLimits::default()
            }),
        };
        assert_eq!(
            body(&mut writer, &"&".repeat(4096), &[], None),
            Err(ScsError::LimitExceeded {
                resource: Resource::HtmlBytes,
                limit: 4096
            })
        );
        assert_eq!(writer.out.capacity(), 0);
        // Wide characters create separate output segments: escape-only checks cannot preflight the line.
        let mut wide_writer = Writer {
            out: String::new(),
            budget: Budget::new(ScsLimits {
                max_html_bytes: 4096,
                ..ScsLimits::default()
            }),
        };
        assert!(body(&mut wide_writer, &"機".repeat(4096), &[], None).is_err());
        assert_eq!(wide_writer.out.capacity(), 0);
        let mut writer = Writer {
            out: String::new(),
            budget: Budget::new(ScsLimits {
                max_html_bytes: 4,
                ..ScsLimits::default()
            }),
        };
        assert!(body(&mut writer, "a", &[Some(129)], Some(SbcsReading::Kana)).is_err());
        assert_eq!(writer.out.capacity(), 0);
        let mut writer = Writer {
            out: String::new(),
            budget: Budget::new(ScsLimits {
                max_html_bytes: 4,
                ..ScsLimits::default()
            }),
        };
        assert!(writer.esc("<&").is_err());
        assert_eq!(writer.out.capacity(), 0);
    }
}
