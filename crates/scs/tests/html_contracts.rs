use serde_json::Value;
use ts5250_scs::{model::*, *};
#[path = "support/html_values.rs"]
mod values;
use values::{array, units};
fn u(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn find(hay: &[u16], needle: &str) -> Option<usize> {
    let needle = u(needle);
    hay.windows(needle.len()).position(|w| w == needle)
}
fn has(hay: &[u16], needle: &str) -> bool {
    find(hay, needle).is_some()
}
fn region<'a>(html: &'a [u16], start: &str, end: &str) -> &'a [u16] {
    let at = find(html, start).unwrap() + u(start).len();
    let tail = &html[at..];
    &tail[..find(tail, end).unwrap()]
}
/// HTMLを文字列へlossy化せず、指定tagのspanだけを構造的に取り出す。
fn spans(html: &[u16], prefix: &str) -> Vec<(Vec<u16>, Vec<u16>)> {
    let mut result = vec![];
    let mut tail = html;
    while let Some(at) = find(tail, prefix) {
        let open_end = at + find(&tail[at..], ">").unwrap() + 1;
        let mut pos = open_end;
        let mut depth = 1;
        while depth > 0 {
            let next_open = find(&tail[pos..], "<span");
            let next_close = find(&tail[pos..], "</span>").unwrap();
            if next_open.is_some_and(|n| n < next_close) {
                pos += next_open.unwrap() + 5;
                depth += 1;
            } else {
                pos += next_close;
                if depth == 1 {
                    break;
                }
                depth -= 1;
                pos += 7;
            }
        }
        result.push((tail[at..open_end].to_vec(), tail[open_end..pos].to_vec()));
        tail = &tail[pos + 7..];
    }
    result
}
/// 変更したsheet layout/旧wide箱/字形内容だけを比較から分け、他の全HTMLを比較する。
fn normalize(html: &[u16], remove_reading: bool) -> Vec<u16> {
    let mut out = html.to_vec();
    let at = find(&out, "<style>").unwrap() + 7;
    let end = at + find(&out[at..], "</style>").unwrap();
    out.drain(at..end);
    let mut pos = 0;
    while let Some(at) = find(&out[pos..], "<div class=\"sheet\" style=\"") {
        let at = pos + at;
        let end = at + find(&out[at..], ">").unwrap() + 1;
        out.splice(at..end, u("<div class=\"sheet\">"));
        pos = at + 19;
    }
    // ogの全style位置/倍率は残し、修正したwidthだけを除く。内容は別の完全assertで照合する。
    let mut locations = vec![];
    let mut cursor = 0;
    for (open, content) in spans(&out, "<span class=\"og\"") {
        let at = cursor + find(&out[cursor..], "<span class=\"og\"").unwrap();
        cursor = at + open.len() + content.len() + 7;
        locations.push((at, open, content));
    }
    for (at, open, content) in locations.into_iter().rev() {
        let mut normalized = open.clone();
        if let Some(width) = find(&normalized, "width:") {
            let end = width + find(&normalized[width..], ";").unwrap() + 1;
            normalized.drain(width..end);
        }
        let end = at + open.len() + content.len();
        out.splice(at..end, normalized.into_iter().chain(u("GLYPH_CONTENT")));
    }
    if remove_reading {
        if let Some(at) = find(&out, "<input class=\"tg\" type=\"checkbox\" id=\"k\"") {
            let end = at + find(&out[at..], ">").unwrap() + 1;
            out.drain(at..end);
        }
        if let Some((open, content)) = spans_label(&out) {
            let at = find(&out, "<label class=\"btn\" for=\"k\">").unwrap();
            out.drain(at..at + open + content + 8);
        }
    }
    out
}
fn spans_label(html: &[u16]) -> Option<(usize, usize)> {
    let at = find(html, "<label class=\"btn\" for=\"k\">")?;
    let open = find(&html[at..], ">")? + 1;
    let content = find(&html[at + open..], "</label>")?;
    Some((open, content))
}
/// コメントだけを落としたCSSの各既存ruleを、新CSSでも完全一致で確認する。
fn css_rules(html: &[u16]) -> Vec<String> {
    let mut css = String::from_utf16(region(html, "<style>", "</style>")).unwrap();
    while let Some(a) = css.find("/*") {
        let b = a + css[a..].find("*/").unwrap() + 2;
        css.replace_range(a..b, "");
    }
    let css: String = css.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let mut rules = vec![];
    let mut start = 0;
    for (i, ch) in css.char_indices() {
        if ch == '{' {
            if let Some(end) = css[i + 1..].find('}')
                && !css[i + 1..i + 1 + end].contains('{')
            {
                rules.push(css[start..i + 2 + end].to_owned());
            }
            start = i + 1;
        } else if ch == '}' {
            start = i + 1;
        }
    }
    rules
}
#[test]
fn all_typed_original_html_preserves_every_unmodified_part_and_checks_each_intentional_change() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../contracts/scs/fixtures.json")).unwrap();
    let mut original = 0;
    let mut corrected = 0;
    let mut skipped = 0;
    for case in fixture["html"]["cases"].as_array().unwrap() {
        if case["scope"] == "js_observation" {
            skipped += 1;
            continue;
        }
        let args = array(&case["args"]);
        let pages = values::pages(&args[0]);
        let meta = values::meta(&args[1]);
        let style = values::style(&args[2]);
        let actual = render_spool_html(&pages, &meta, &style).unwrap();
        let expected = units(&case["outcome"]["ok"]["units"]);
        let raw_only = case["id"] == "raw-only";
        assert_eq!(
            normalize(&actual, raw_only),
            normalize(&expected, raw_only),
            "HTML {}",
            case["id"]
        );
        let css = css_rules(&actual);
        for rule in css_rules(&expected) {
            assert!(css.contains(&rule), "CSS {} missing {rule}", case["id"]);
        }
        let actual_glyphs = spans(&actual, "<span class=\"og\"");
        let expected_glyphs = spans(&expected, "<span class=\"og\"");
        assert_eq!(actual_glyphs.len(), expected_glyphs.len());
        for ((open, content), (old_open, old_content)) in actual_glyphs.iter().zip(&expected_glyphs)
        {
            if has(old_open, "width:") {
                assert!(has(open, "width:2ch;"), "wide box {}", case["id"]);
            }
            if style.sbcs.is_some_and(|s| s.host == SbcsReading::Latin)
                && has(old_open, "left:0ch;")
            {
                assert_eq!(
                    content,
                    &u("<span class=\"va\">a</span><span class=\"vb\">ｱ</span>")
                );
            } else {
                assert_eq!(content, old_content, "glyph {}", case["id"]);
            }
        }
        // layoutだけをnormalizeした分は原版captionのcolsと入力行数から独立に照合する。
        let fallback = LogicalPage {
            rows: 1,
            cols: 1,
            lines: vec![vec![]],
            ..LogicalPage::default()
        };
        let list = if pages.is_empty() {
            std::slice::from_ref(&fallback)
        } else {
            &pages
        };
        let max = list.iter().map(|p| p.cols).max().unwrap();
        for p in list {
            let cols = if p.rows == 0 { max } else { p.cols };
            assert!(has(
                &actual,
                &format!(
                    "width:calc({cols}ch + 2em);min-height:calc({} * 1.35em + 3em)",
                    p.lines.len()
                )
            ));
        }
        assert!(has(&actual, "#g0:focus-visible ~ .page label[for=g1]"));
        assert!(has(&actual, "#s0:focus-visible ~ .page label[for=s1]"));
        assert!(!has(&actual, "<script"));
        assert!(!has(&actual, "<link"));
        assert!(!has(&actual, "<img"));
        if raw_only {
            assert!(has(&actual, "id=\"k\" checked"));
            assert!(has(&actual, "表示コード: "));
        }
        match case["scope"].as_str().unwrap() {
            "original_replay" => original += 1,
            "intentional_correction" => corrected += 1,
            _ => panic!("unexpected scope"),
        }
    }
    assert_eq!((original, corrected, skipped), (38, 7, 5));
}

fn rendered(pages: &[LogicalPage], meta: &SpoolHtmlMeta, style: &SpoolHtmlStyle) -> Vec<u16> {
    render_spool_html(pages, meta, style).unwrap()
}
fn page() -> LogicalPage {
    LogicalPage {
        rows: 1,
        cols: 1,
        lines: vec![vec![65]],
        ..LogicalPage::default()
    }
}
fn paint_page() -> LogicalPage {
    LogicalPage {
        rows: 1,
        cols: 1,
        lines: vec![vec![65]],
        raw: Some(vec![vec![Some(193)]]),
        shifts: Some(vec![vec![ShiftMark {
            col: 1.0,
            width: 1,
            kind: ShiftKind::So,
        }]]),
        decor: Some(vec![Some(RowDecor {
            glyphs: Some(vec![OverGlyph {
                x: 0.0,
                text: u("LEGACY_SHOULD_NOT_DRAW"),
                scale: 1.0,
                raw: None,
            }]),
            h: Some(vec![HRule {
                x1: 0.0,
                x2: 4.0,
                style: RuleStyle {
                    dotted: false,
                    weight: RuleWeight::Thin,
                },
            }]),
            v: None,
        })]),
        paint: Some(vec![Some(PaintRow {
            glyphs: vec![
                PaintGlyph {
                    x: 0.0,
                    text: vec![97],
                    raw: Some(129),
                    columns: GlyphColumns::Sbcs1,
                    scale_x: FontScale::Double,
                    scale_y: FontScale::Double,
                    origin: VerticalOrigin::FontTop,
                },
                PaintGlyph {
                    x: 2.0,
                    text: u("漢"),
                    raw: None,
                    columns: GlyphColumns::Dbcs2,
                    scale_x: FontScale::Half,
                    scale_y: FontScale::Half,
                    origin: VerticalOrigin::Baseline,
                },
            ],
        })]),
    }
}
#[test]
fn paint_is_the_sole_ordered_visible_layer_and_reading_tracks_raw_only_glyphs() {
    let page = paint_page();
    let style = SpoolHtmlStyle {
        sbcs: Some(SpoolSbcsToggle {
            host: SbcsReading::Latin,
            initial: Some(SbcsReading::Kana),
        }),
        ..SpoolHtmlStyle::default()
    };
    let html = rendered(&[page], &SpoolHtmlMeta::default(), &style);
    assert!(has(&html, "id=\"k\" checked"));
    assert!(!has(&html, "LEGACY_SHOULD_NOT_DRAW"));
    assert_eq!(spans(&html, "<span class=\"og\"").len(), 0);
    assert!(has(&html, "<span class=\"semantic\">A</span>"));
    let anchors = spans(&html, "<span class=\"paint-anchor");
    assert_eq!(anchors.len(), 3);
    assert!(has(&anchors[0].0, " top va"));
    assert!(has(&anchors[1].0, " top vb"));
    assert!(has(&anchors[0].0, "aria-hidden=\"true\""));
    assert!(has(&anchors[0].1, "width:1ch"));
    assert!(has(&anchors[0].1, "scale(2,2)"));
    assert!(has(&anchors[0].1, "text-before-edge\">a</text>"));
    assert!(has(&anchors[1].1, "text-before-edge\">ｱ</text>"));
    assert!(has(&anchors[2].0, "left:2ch"));
    assert!(has(&anchors[2].1, "width:2ch"));
    assert!(has(&anchors[2].1, "scale(0.5,0.5)"));
    assert!(has(&anchors[2].1, "alphabetic\">漢</text>"));
    assert!(has(&html, "height:1em"));
    assert!(has(&html, "#g1:focus ~ .page label[for=g2]"));
    assert!(has(&html, "#pg0:focus ~ .page label[for=pg0]"));
    assert!(has(&html, "width:calc(3ch + 2em)"));
    assert!(
        find(&html, "class=\"paint-anchor").unwrap() < find(&html, "class=\"semantic\"").unwrap()
    );
    assert_eq!(spans(&html, "<span class=\"so\"").len(), 1);
    assert_eq!(spans(&html, "<span class=\"hr\"").len(), 1);
    assert!(has(&html, ".sheet .paint-anchor.vb{display:none}"));
    assert!(has(&html, ".paint-anchor.vb{display:inline-block}"));
    for i in 0..7 {
        assert!(has(
            &html,
            &format!("#g{i}:focus-visible ~ .page label[for=g{}]", (i + 1) % 7)
        ));
    }
}
#[test]
fn escape_raw_units_empty_metadata_and_unknown_font_keep_their_public_meaning() {
    let bad = vec![60, 38, 62, 34, 39, 0xd800, 65, 0xdc00];
    let mut p = page();
    p.lines = vec![bad.clone()];
    let meta = SpoolHtmlMeta {
        title: Some(bad.clone()),
        note: Some(vec![]),
        host: Some(vec![]),
        ..SpoolHtmlMeta::default()
    };
    let html = rendered(
        &[p],
        &meta,
        &SpoolHtmlStyle {
            font: Some(vec![0xd800]),
            ..SpoolHtmlStyle::default()
        },
    );
    let mut escaped = u("&lt;&amp;&gt;&quot;&#39;");
    escaped.extend([0xd800, 65, 0xdc00]);
    assert_eq!(region(&html, "<title>", "</title>"), escaped);
    assert!(has(&html, "id=\"g0\" checked"));
    assert!(!has(&html, "<dt>注記</dt>"));
    assert!(!has(&html, "<dt>接続先</dt>"));
    let empty = rendered(
        &[],
        &SpoolHtmlMeta {
            title: Some(vec![]),
            ..SpoolHtmlMeta::default()
        },
        &SpoolHtmlStyle::default(),
    );
    assert!(has(&empty, "<title></title>"));
    assert!(has(&empty, "<dt>ページ数</dt><dd>0</dd>"));
    assert!(has(&empty, "data-page=\"1\""));
    // 制御先頭の巨大legacy textは可視化が空白1つ。判定も描画も元textをcloneしない。
    let mut legacy = page();
    legacy.decor = Some(vec![Some(RowDecor {
        glyphs: Some(vec![OverGlyph {
            x: 0.0,
            text: std::iter::once(0)
                .chain(std::iter::repeat_n(65, 1048576))
                .collect(),
            scale: 1.0,
            raw: Some(0),
        }]),
        ..RowDecor::default()
    })]);
    let reading = SpoolHtmlStyle {
        sbcs: Some(SpoolSbcsToggle {
            host: SbcsReading::Latin,
            initial: None,
        }),
        ..SpoolHtmlStyle::default()
    };
    let huge = rendered(&[legacy.clone()], &SpoolHtmlMeta::default(), &reading);
    legacy.decor.as_mut().unwrap()[0]
        .as_mut()
        .unwrap()
        .glyphs
        .as_mut()
        .unwrap()[0]
        .text = vec![0];
    assert_eq!(
        huge,
        rendered(&[legacy], &SpoolHtmlMeta::default(), &reading)
    );
    assert!(!has(&huge, "id=\"k\""));
    let huge_font = SpoolHtmlStyle {
        font: Some(vec![65; 1048576]),
        ..SpoolHtmlStyle::default()
    };
    assert_eq!(
        rendered(&[page()], &SpoolHtmlMeta::default(), &huge_font),
        rendered(
            &[page()],
            &SpoolHtmlMeta::default(),
            &SpoolHtmlStyle::default()
        )
    );
}
fn limits(resource: Resource, limit: usize) -> ScsLimits {
    let mut limits = ScsLimits::default();
    match resource {
        Resource::Pages => limits.max_pages = limit,
        Resource::RowSlots => limits.max_row_slots = limit,
        Resource::DecorRecords => limits.max_decor_records = limit,
        Resource::RecordedGlyphs => limits.max_recorded_glyphs = limit,
        Resource::HtmlUnits => limits.max_html_units = limit,
        _ => panic!("not an HTML resource"),
    };
    limits
}
#[test]
fn html_limits_are_cumulative_and_output_exact_without_cloning_giant_rejected_inputs() {
    let meta = SpoolHtmlMeta::default();
    let style = SpoolHtmlStyle::default();
    for (resource, limit, pages) in [
        (Resource::Pages, 1, vec![page(), page()]),
        (Resource::RowSlots, 1, vec![page(), page()]),
        (Resource::DecorRecords, 0, vec![paint_page()]),
        (Resource::RecordedGlyphs, 1, vec![paint_page()]),
    ] {
        assert_eq!(
            render_spool_html_with_limits(&pages, &meta, &style, limits(resource, limit)),
            Err(ScsError::LimitExceeded { resource, limit })
        );
    }
    for (resource, limit) in [(Resource::DecorRecords, 7), (Resource::RecordedGlyphs, 3)] {
        assert_eq!(
            render_spool_html_with_limits(
                &[paint_page(), paint_page()],
                &meta,
                &style,
                limits(resource, limit)
            ),
            Err(ScsError::LimitExceeded { resource, limit })
        );
    }
    let expected = rendered(&[page()], &meta, &style);
    assert_eq!(
        render_spool_html_with_limits(
            &[page()],
            &meta,
            &style,
            limits(Resource::HtmlUnits, expected.len())
        )
        .unwrap(),
        expected
    );
    assert_eq!(
        render_spool_html_with_limits(
            &[page()],
            &meta,
            &style,
            limits(Resource::HtmlUnits, expected.len() - 1)
        ),
        Err(ScsError::LimitExceeded {
            resource: Resource::HtmlUnits,
            limit: expected.len() - 1
        })
    );
    let giant = LogicalPage {
        lines: vec![vec![38; 1048576]],
        ..page()
    };
    let result =
        render_spool_html_with_limits(&[giant], &meta, &style, limits(Resource::HtmlUnits, 20000));
    assert!(matches!(
        result,
        Err(ScsError::LimitExceeded {
            resource: Resource::HtmlUnits,
            ..
        })
    ));
    let mut bad = paint_page();
    bad.paint.as_mut().unwrap()[0].as_mut().unwrap().glyphs[0].x = f64::NAN;
    assert!(matches!(
        render_spool_html(&[bad], &meta, &style),
        Err(ScsError::InvalidPaint { .. })
    ));
    // 巨大なunknown fontもcandidateとのunit比較だけなので、不要な修復/cloneを行わない。
    let result = render_spool_html_with_limits(
        &[page()],
        &meta,
        &SpoolHtmlStyle {
            font: Some(vec![65; 1048576]),
            ..SpoolHtmlStyle::default()
        },
        limits(Resource::HtmlUnits, expected.len()),
    )
    .unwrap();
    assert_eq!(result, expected);
}

#[test]
fn sbcs_unicode_width_mismatch_retains_all_semantic_units_and_stream_width() {
    let pages = ScsDecoder::new(37).unwrap().decode(&[181; 200]).unwrap();
    assert_eq!((pages[0].cols, pages[0].rows), (200, 1));
    assert_eq!(pages[0].lines, [vec![167; 200]]);
    let glyphs = &pages[0].paint.as_ref().unwrap()[0].as_ref().unwrap().glyphs;
    assert_eq!(glyphs.len(), 200);
    for (index, glyph) in glyphs.iter().enumerate() {
        assert_eq!(glyph.text, [167]);
        assert_eq!(glyph.x, index as f64);
        assert_eq!(glyph.columns, GlyphColumns::Sbcs1);
        assert_eq!(glyph.raw, Some(181));
        assert_eq!(
            (glyph.scale_x, glyph.scale_y, glyph.origin),
            (
                FontScale::Normal,
                FontScale::Normal,
                VerticalOrigin::Baseline
            )
        );
    }
    let html = rendered(
        &pages,
        &SpoolHtmlMeta::default(),
        &SpoolHtmlStyle::default(),
    );
    assert_eq!(
        region(&html, "<span class=\"semantic\">", "</div>")
            .iter()
            .filter(|u| **u == 167)
            .count(),
        200
    );
    assert_eq!(html.iter().filter(|u| **u == 167).count(), 400);
    assert!(has(
        &html,
        ".semantic{color:transparent;display:inline-block;max-width:100%;overflow:hidden;vertical-align:top}"
    ));
    assert!(has(&html, "width:calc(200ch + 2em)"));
    assert!(!has(&html, "id=\"k\""));
}
