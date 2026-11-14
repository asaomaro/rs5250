//! 原版packages/scs/src/spool-html.tsのCSS入力/ラベル方式を引き継ぐ自己完結帳票。
//! 本文は検索/コピーの値、paintは字形の唯一の描画経路（20261114-native-scs D3/D9/D11）。
use crate::budget::Budget;
use crate::model::*;
use crate::report_line::{self, ReportSeg, RuleLineStyle, SbcsReading};
use crate::text::{eq_ascii, escaped, number};
use ts5250_base::evidence_fonts::EVIDENCE_FONTS;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpoolHtmlMeta {
    pub captured_at: Option<Vec<u16>>,
    pub session_id: Option<Vec<u16>>,
    pub host: Option<Vec<u16>>,
    pub spool_id: Option<Vec<u16>>,
    pub title: Option<Vec<u16>>,
    pub note: Option<Vec<u16>>,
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
    pub font: Option<Vec<u16>>,
}
struct Writer {
    out: Vec<u16>,
    budget: Budget,
}
impl Writer {
    /// 全appendを同じ累積予算へ通し、UTF16を修復せずに返す。
    fn raw(&mut self, text: &[u16]) -> Result<(), ScsError> {
        self.budget.charge(Resource::HtmlUnits, text.len())?;
        self.out.extend_from_slice(text);
        Ok(())
    }
    /// 静的/数値ASCIIも、出力単位の確保前検査を省略しない。
    fn push(&mut self, text: &str) -> Result<(), ScsError> {
        self.budget
            .charge(Resource::HtmlUnits, text.encode_utf16().count())?;
        self.out.extend(text.encode_utf16());
        Ok(())
    }
    /// 文字値は本文/属性共通escape。孤立unitも置換しない。
    fn esc(&mut self, text: &[u16]) -> Result<(), ScsError> {
        for unit in escaped(text) {
            self.raw(&[unit])?;
        }
        Ok(())
    }
    /// 巨大本文をreport関数がcloneする前に、必ず必要な出力量を先行検査する。
    fn text_budget(&self, units: usize) -> Result<(), ScsError> {
        self.budget.ensure(Resource::HtmlUnits, units)
    }
}
/// 外部資産/時計/JSを使わず、指定値だけからraw UTF16 HTMLを作る。
pub fn render_spool_html(
    pages: &[LogicalPage],
    meta: &SpoolHtmlMeta,
    style: &SpoolHtmlStyle,
) -> Result<Vec<u16>, ScsError> {
    render_spool_html_with_limits(pages, meta, style, ScsLimits::default())
}
/// 描画入力と出力へ独立した1render全体の累積予算を適用する。
pub fn render_spool_html_with_limits(
    pages: &[LogicalPage],
    meta: &SpoolHtmlMeta,
    style: &SpoolHtmlStyle,
    limits: ScsLimits,
) -> Result<Vec<u16>, ScsError> {
    let mut w = Writer {
        out: vec![],
        budget: Budget::new(limits),
    };
    let original_page_count = pages.len();
    let placeholder = LogicalPage {
        rows: 1,
        cols: 1,
        lines: vec![vec![]],
        ..LogicalPage::default()
    };
    let pages = if pages.is_empty() {
        std::slice::from_ref(&placeholder)
    } else {
        pages
    };
    w.budget.charge(Resource::Pages, pages.len())?;
    preflight(&mut w, pages)?;
    let title = meta
        .title
        .as_deref()
        .unwrap_or(&[53, 50, 53, 48, 32, 0x30b9, 0x30d7, 0x30fc, 0x30eb]);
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
        .and_then(|id| {
            EVIDENCE_FONTS
                .iter()
                .position(|f| f.id.len() == id.len() && eq_ascii(id, f.id))
        })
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
        w.esc(&font.label.encode_utf16().collect::<Vec<_>>())?;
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
    meta_row(
        &mut w,
        "ページ数",
        &count.to_string().encode_utf16().collect::<Vec<_>>(),
    )?;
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
        for row in p.shifts.iter().flatten() {
            w.budget.charge(Resource::DecorRecords, row.len())?;
        }
        for d in p.decor.iter().flatten().flatten() {
            w.budget.charge(Resource::DecorRecords, 1)?;
            for n in [
                d.glyphs.as_ref().map_or(0, Vec::len),
                d.h.as_ref().map_or(0, Vec::len),
                d.v.as_ref().map_or(0, Vec::len),
            ] {
                w.budget.charge(Resource::DecorRecords, n)?;
            }
        }
        for (index, line) in p.lines.iter().enumerate() {
            w.text_budget(line.len())?;
            if let Some(row) = p
                .paint
                .as_ref()
                .and_then(|r| r.get(index))
                .and_then(Option::as_ref)
            {
                w.budget
                    .charge(Resource::RecordedGlyphs, row.glyphs.len())?;
                for g in &row.glyphs {
                    w.text_budget(g.text.len())?;
                }
            } else if let Some(gs) = p
                .decor
                .as_ref()
                .and_then(|r| r.get(index))
                .and_then(Option::as_ref)
                .and_then(|d| d.glyphs.as_ref())
            {
                w.budget.charge(Resource::RecordedGlyphs, gs.len())?;
                for g in gs {
                    w.text_budget(display_len(&g.text))?;
                }
            }
        }
        paint_extent(p)?;
    }
    Ok(())
}
/// 空/制御先頭なら全体が空白1つになる原版の可視化を、cloneせず長さ判定する。
fn display_len(text: &[u16]) -> usize {
    visible_slice(text).len()
}
/// 判定だけではcloneせず、先頭制御字を空白へ置いた可視値を借用する。
fn visible_slice(text: &[u16]) -> &[u16] {
    report_line::displayable_slice(text)
}

/// 表示するglyphだけを調べ、raw-only行でも操作部品を隠さない。
fn has_alt(pages: &[LogicalPage], alt: SbcsReading) -> bool {
    pages.iter().any(|p| {
        p.lines.iter().enumerate().any(|(r, line)| {
            let raw = p.raw.as_ref().and_then(|v| v.get(r)).map(Vec::as_slice);
            if report_line::line_has_alt(line, raw, alt) {
                return true;
            }
            if let Some(row) = p
                .paint
                .as_ref()
                .and_then(|v| v.get(r))
                .and_then(Option::as_ref)
            {
                row.glyphs.iter().any(|g| {
                    g.columns == GlyphColumns::Sbcs1
                        && g.raw
                            .is_some_and(|b| report_line::recode(b, alt) != visible_slice(&g.text))
                })
            } else {
                p.decor
                    .as_ref()
                    .and_then(|v| v.get(r))
                    .and_then(Option::as_ref)
                    .and_then(|d| d.glyphs.as_ref())
                    .is_some_and(|gs| {
                        gs.iter().any(|g| {
                            let wide = report_line::wide(visible_slice(&g.text));
                            !wide
                                && g.raw.is_some_and(|b| {
                                    report_line::recode(b, alt) != visible_slice(&g.text)
                                })
                        })
                    })
            }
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
fn meta_row(w: &mut Writer, label: &str, value: &[u16]) -> Result<(), ScsError> {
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
            if paint.is_none() {
                for glyph in decor.glyphs.iter().flatten() {
                    legacy_glyph(w, glyph, alt)?;
                }
            }
            rules(w, decor)?;
        }
        w.push("</div>")?;
    }
    w.push("</div></div></figure>")
}
/// 長い行も小さなcodepoint単位の既存report結果で測り、全行cloneの前に実出力量を検査する。
fn measure_body(
    w: &Writer,
    line: &[u16],
    raw: &[Option<u8>],
    alt: Option<SbcsReading>,
) -> Result<(), ScsError> {
    let mut count = 0;
    let mut active = None;
    let mut col = 0;
    for point in crate::text::code_points(line) {
        for segment in report_line::report_line_segs(point, &[raw.get(col).copied().flatten()], alt)
        {
            let amount = match segment {
                ReportSeg::Wide { text } => {
                    active = None;
                    col += 2;
                    "<span class=\"w\"></span>".len() + escaped(&text).count()
                }
                ReportSeg::Text { text, alt } => {
                    let diff = alt.is_some();
                    let wrapper = if active != Some(diff) && diff {
                        "<span class=\"va\"></span><span class=\"vb\"></span>".len()
                    } else {
                        0
                    };
                    active = Some(diff);
                    col += 1;
                    wrapper
                        + escaped(&text).count()
                        + alt.as_ref().map_or(0, |a| escaped(a).count())
                }
            };
            count = w.budget.sum(Resource::HtmlUnits, count, amount)?;
        }
    }
    Ok(())
}
/// report-lineと同じsegmentationを使い、本文の選択/検索文字列を維持する。
fn body(
    w: &mut Writer,
    line: &[u16],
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
/// raw付きglyphは現在読みと反対読みの両方を持たせ、片方だけCSSで描く。
fn glyph_content(
    w: &mut Writer,
    text: &[u16],
    raw: Option<u8>,
    narrow: bool,
    alt: Option<SbcsReading>,
) -> Result<(), ScsError> {
    let alternate = match (narrow, raw, alt) {
        (true, Some(byte), Some(reading)) => Some(report_line::recode(byte, reading)),
        _ => None,
    };
    if let Some(other) = alternate.filter(|a| a != text) {
        w.push("<span class=\"va\">")?;
        w.esc(text)?;
        w.push("</span><span class=\"vb\">")?;
        w.esc(&other)?;
        w.push("</span>")?;
    } else {
        w.esc(text)?;
    }
    Ok(())
}
/// legacyの全角箱は基礎2chにし、scaleXを二重に箱幅へ掛けない。
fn legacy_glyph(w: &mut Writer, g: &OverGlyph, alt: Option<SbcsReading>) -> Result<(), ScsError> {
    let text = visible_slice(&g.text);
    let wide = report_line::wide(text);

    w.push(&format!(
        "<span class=\"og\" style=\"left:{}ch;",
        number(g.x)
    ))?;
    if wide {
        w.push("width:2ch;")?;
    }
    if g.scale != 1.0 {
        w.push(&format!(
            "transform:scaleX({});transform-origin:0 0;",
            number(g.scale)
        ))?;
    }
    w.push("\">")?;
    glyph_content(w, text, g.raw, !wide, alt)?;
    w.push("</span>")
}
/// 0幅anchorは本文より前へ置き、全glyphのflow起点を行左端に保つ。
fn paint_glyph(w: &mut Writer, g: &PaintGlyph, alt: Option<SbcsReading>) -> Result<(), ScsError> {
    w.text_budget(g.text.len())?;
    let view = report_line::paint_glyph_view(g, None);
    let alternate = match (g.columns, g.raw, alt) {
        (GlyphColumns::Sbcs1, Some(byte), Some(reading)) => {
            Some(report_line::recode(byte, reading))
        }
        _ => None,
    };
    let variants = if let Some(alt) = alternate.filter(|a| *a != view.text) {
        vec![(Some("va"), view.text), (Some("vb"), alt)]
    } else {
        vec![(None, view.text)]
    };
    for (class, text) in variants {
        let top = g.origin == VerticalOrigin::FontTop;
        w.push(&format!("<span class=\"paint-anchor{}{}\" aria-hidden=\"true\" style=\"left:{}ch\"><svg xmlns=\"http://www.w3.org/2000/svg\" style=\"width:{}ch\"><g transform=\"scale({},{})\"><text x=\"50%\" y=\"0\" text-anchor=\"middle\" dominant-baseline=\"{}\">",if top{" top"}else{""},class.map_or(String::new(),|s|format!(" {s}")),number(g.x),g.columns.as_u8(),number(g.scale_x.as_f64()),number(g.scale_y.as_f64()),if top{"text-before-edge"}else{"alphabetic"}))?;
        w.esc(&text)?;
        w.push("</text></g></svg></span>")?;
    }
    Ok(())
}
/// 罫線はpaint/legacy共通で字形の後ろに重ね、印字文字へ混ぜない。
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
    fn escaped_body_budget_is_measured_before_whole_line_copy_or_output_allocation() {
        let mut writer = Writer {
            out: vec![],
            budget: Budget::new(ScsLimits {
                max_html_units: 4096,
                ..ScsLimits::default()
            }),
        };
        // 入力長は予算内でも、escape後は5倍。全行のreport Vecを作る前に止める。
        assert_eq!(
            body(&mut writer, &vec![38; 4096], &[], None),
            Err(ScsError::LimitExceeded {
                resource: Resource::HtmlUnits,
                limit: 4096
            })
        );
        assert_eq!(writer.out.capacity(), 0);
        let mut writer = Writer {
            out: vec![],
            budget: Budget::new(ScsLimits {
                max_html_units: 4,
                ..ScsLimits::default()
            }),
        };
        assert!(body(&mut writer, &[97], &[Some(129)], Some(SbcsReading::Kana)).is_err());
        assert_eq!(writer.out.capacity(), 0);
    }
}
