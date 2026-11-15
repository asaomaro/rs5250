//! Native HTML, print history, reading controls and strict UTF8 budgets.
use ts5250_scs::{model::*, *};
fn glyph(text: char) -> PaintGlyph {
    PaintGlyph {
        x: 0.5,
        text,
        raw: Some(129),
        columns: GlyphColumns::Sbcs1,
        scale_x: FontScale::Half,
        scale_y: FontScale::Double,
        origin: VerticalOrigin::FontTop,
    }
}
fn page() -> LogicalPage {
    LogicalPage {
        rows: 1,
        cols: 2,
        lines: vec!["a機".into()],
        raw: Some(vec![vec![Some(129), None]]),
        ..LogicalPage::default()
    }
}
fn painted() -> LogicalPage {
    let mut page = page();
    page.paint = Some(vec![Some(PaintRow {
        glyphs: vec![
            glyph('a'),
            PaintGlyph {
                x: 2.0,
                text: '𠀋',
                raw: None,
                columns: GlyphColumns::Dbcs2,
                scale_x: FontScale::Normal,
                scale_y: FontScale::Normal,
                origin: VerticalOrigin::Baseline,
            },
        ],
    })]);
    page
}
fn style() -> SpoolHtmlStyle {
    SpoolHtmlStyle {
        sbcs: Some(SpoolSbcsToggle {
            host: SbcsReading::Latin,
            initial: None,
        }),
        ..SpoolHtmlStyle::default()
    }
}
fn render(page: LogicalPage) -> String {
    render_spool_html(&[page], &SpoolHtmlMeta::default(), &style()).unwrap()
}
#[test]
fn ordinary_body_and_paint_have_distinct_copy_and_physical_geometry() {
    let normal = render(page());
    assert!(!normal.contains("<span class=\"semantic\">"));
    assert!(!normal.contains("<svg"));
    assert!(normal.contains("<span class=\"w\">機</span>"));
    let html = render(painted());
    assert_eq!(html.matches("<svg ").count(), 3); // two readings of SBCS, one supplementary DBCS.
    assert!(html.contains("left:0.5ch"));
    assert!(html.contains("scale(0.5,2)"));
    assert!(html.contains("dominant-baseline=\"text-before-edge\""));
    assert!(html.contains("width:2ch\"><g transform=\"scale(1,1)\""));
    assert!(html.contains(">𠀋</text>"));
    assert!(html.contains("<span class=\"semantic\">"));
    assert!(html.contains("<span class=\"va\">a</span><span class=\"vb\">ｱ</span>"));
    assert!(!html.contains("class=\"og\""));
    assert!(!html.contains(".og{"));
    for forbidden in ["<script", "<link", "<img", "<iframe"] {
        assert!(!html.contains(forbidden));
    }
    assert!(html.contains("@media print"));
    assert!(html.contains(":focus ~ .page"));
    assert_eq!(html.matches("name=\"g\"").count(), 7);
}
#[test]
fn raw_only_paint_exposes_reading_without_semantic_text() {
    let mut page = painted();
    page.lines[0].clear();
    page.raw = None;
    let html = render(page);
    assert!(html.contains("id=\"k\""));
    assert!(html.contains("<span class=\"semantic\"></span>"));
    let mut page = painted();
    page.paint.as_mut().unwrap()[0].as_mut().unwrap().glyphs[0].columns = GlyphColumns::Dbcs2;
    page.paint.as_mut().unwrap()[0].as_mut().unwrap().glyphs[0].raw = None;
    page.lines[0].clear();
    page.raw = None;
    assert!(!render(page).contains("id=\"k\""));
}
#[test]
fn signed_fractional_rules_and_all_nonfinite_drawing_inputs_are_checked() {
    let mut page = painted();
    page.decor = Some(vec![Some(RowDecor {
        h: Some(vec![HRule {
            x1: -1.5,
            x2: 2.25,
            style: RuleStyle {
                dotted: true,
                weight: RuleWeight::Bold,
            },
        }]),
        v: Some(vec![VRule {
            x: -0.5,
            style: RuleStyle {
                dotted: false,
                weight: RuleWeight::Pair,
            },
        }]),
    })]);
    let html = render(page.clone());
    assert!(html.contains("left:-1.5ch;width:3.75ch;border-bottom:2px dotted"));
    assert!(html.contains("left:-0.5ch;border-left:3px double"));
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut p = page.clone();
        p.decor.as_mut().unwrap()[0]
            .as_mut()
            .unwrap()
            .h
            .as_mut()
            .unwrap()[0]
            .x1 = bad;
        assert!(render_spool_html(&[p], &SpoolHtmlMeta::default(), &style()).is_err());
        let mut p = page.clone();
        p.decor.as_mut().unwrap()[0]
            .as_mut()
            .unwrap()
            .v
            .as_mut()
            .unwrap()[0]
            .x = bad;
        assert!(render_spool_html(&[p], &SpoolHtmlMeta::default(), &style()).is_err());
        let mut p = page.clone();
        p.shifts = Some(vec![vec![ShiftMark {
            col: bad,
            width: 1,
            kind: ShiftKind::So,
        }]]);
        assert!(render_spool_html(&[p], &SpoolHtmlMeta::default(), &style()).is_err());
        let mut p = page.clone();
        p.paint.as_mut().unwrap()[0].as_mut().unwrap().glyphs[0].x = bad;
        assert!(render_spool_html(&[p], &SpoolHtmlMeta::default(), &style()).is_err());
    }
    let mut p = page;
    p.paint.as_mut().unwrap()[0].as_mut().unwrap().glyphs[0].x = -0.0;
    assert!(!render(p).contains("left:-0ch"));
}
#[test]
fn paint_extent_keeps_native_row_scales_and_rejects_invalid_model() {
    let mut p = painted();
    let extent = paint_extent(&p).unwrap();
    assert_eq!(extent.right, 4.0);
    assert_eq!(extent.row_scales, [2.0]);
    p.paint.as_mut().unwrap()[0].as_mut().unwrap().glyphs[0].x = -0.5;
    assert!(paint_extent(&p).is_err());
    let mut p = painted();
    p.paint.as_mut().unwrap()[0].as_mut().unwrap().glyphs[0].origin = VerticalOrigin::Baseline;
    assert!(paint_extent(&p).is_err());
    let mut p = painted();
    p.paint.as_mut().unwrap()[0].as_mut().unwrap().glyphs[1].raw = Some(1);
    assert!(paint_extent(&p).is_err());
    let mut p = painted();
    p.rows = 0;
    assert!(paint_extent(&p).is_err());
}
#[test]
fn utf8_and_escape_expansion_have_exact_cumulative_byte_budgets() {
    let p = painted();
    let html = render(p.clone());
    assert!(html.len() > html.chars().count());
    let exact = ScsLimits {
        max_html_bytes: html.len(),
        ..ScsLimits::default()
    };
    assert_eq!(
        render_spool_html_with_limits(
            std::slice::from_ref(&p),
            &SpoolHtmlMeta::default(),
            &style(),
            exact
        )
        .unwrap(),
        html
    );
    assert_eq!(
        render_spool_html_with_limits(
            std::slice::from_ref(&p),
            &SpoolHtmlMeta::default(),
            &style(),
            ScsLimits {
                max_html_bytes: html.len() - 1,
                ..exact
            }
        ),
        Err(ScsError::LimitExceeded {
            resource: Resource::HtmlBytes,
            limit: html.len() - 1
        })
    );
    for (limits, resource, limit) in [
        (
            ScsLimits {
                max_pages: 1,
                ..ScsLimits::default()
            },
            Resource::Pages,
            1,
        ),
        (
            ScsLimits {
                max_row_slots: 1,
                ..ScsLimits::default()
            },
            Resource::RowSlots,
            1,
        ),
        (
            ScsLimits {
                max_recorded_glyphs: 2,
                ..ScsLimits::default()
            },
            Resource::RecordedGlyphs,
            2,
        ),
        (
            ScsLimits {
                max_output_text_bytes: 8,
                ..ScsLimits::default()
            },
            Resource::OutputTextBytes,
            8,
        ),
    ] {
        assert_eq!(
            render_spool_html_with_limits(
                &[p.clone(), p.clone()],
                &SpoolHtmlMeta::default(),
                &style(),
                limits
            ),
            Err(ScsError::LimitExceeded { resource, limit })
        );
    }
    let mut p = page();
    p.raw = None;
    p.lines[0] = "<&>\"'𠀋".into();
    let html = render(p);
    assert!(html.contains("&lt;&amp;&gt;&quot;&#39;"));
    assert!(html.contains("𠀋"));
    let meta = SpoolHtmlMeta {
        title: Some("<native>𠀋".into()),
        note: Some("a&b".into()),
        ..SpoolHtmlMeta::default()
    };
    let html = render_spool_html(&[], &meta, &SpoolHtmlStyle::default()).unwrap();
    assert!(html.contains("&lt;native&gt;𠀋"));
    assert!(html.contains("ページ数</dt><dd>0</dd>"));
}
#[test]
fn stream_width_mismatch_keeps_semantic_text_without_extra_width() {
    let pages = ScsDecoder::new(37).unwrap().decode(&[181; 200]).unwrap();
    assert_eq!(pages[0].lines[0], "§".repeat(200));
    let glyphs = &pages[0].paint.as_ref().unwrap()[0].as_ref().unwrap().glyphs;
    assert_eq!(glyphs.len(), 200);
    assert!(glyphs.iter().all(|g| g.columns == GlyphColumns::Sbcs1));
    let html = render_spool_html(
        &pages,
        &SpoolHtmlMeta::default(),
        &SpoolHtmlStyle::default(),
    )
    .unwrap();
    assert!(html.contains("width:calc(200ch + 2em)"));
    assert!(html.contains("max-width:100%;overflow:hidden"));
    assert_eq!(html.matches("<svg ").count(), 200);
}

#[test]
fn scalar_raw_preflight_rejects_physical_or_utf8_shapes_without_repair() {
    for raw in [
        vec![],
        vec![vec![]],
        vec![vec![Some(129), None, None]],
        vec![vec![Some(129), None], vec![]],
    ] {
        let mut p = page();
        p.raw = Some(raw);
        assert!(matches!(
            render_spool_html(&[p], &SpoolHtmlMeta::default(), &style()),
            Err(ScsError::InvalidModel { .. })
        ));
    }
    let mut p = painted();
    p.lines[0] = "𠀋a".into();
    p.raw = Some(vec![vec![None, Some(129)]]);
    let html = render(p);
    assert!(html.contains("𠀋"));
    assert!(html.contains("<span class=\"vb\">ｱ</span>"));
    let page = ScsDecoder::new(37)
        .unwrap()
        .decode(&[181, 129, 130])
        .unwrap()
        .remove(0);
    let html = render(page);
    assert!(html.contains("<span class=\"va\">§ab</span><span class=\"vb\">vｱｲ</span>"));
    assert_eq!(html.matches("<svg ").count(), 6);
}
