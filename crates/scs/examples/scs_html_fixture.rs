//! Native検証用の固定合成artifact。StringをUTF8のまま保存する。
use ts5250_scs::{
    SbcsReading, ScsDecoder, ShiftMarkView, SpoolHtmlMeta, SpoolHtmlStyle, SpoolSbcsToggle,
    model::*, render_spool_html,
};
/// 通常body、paintのみ、stream幅差を同じnative rendererへ渡す。
fn fixture(kind: &str) -> Result<(Vec<LogicalPage>, SpoolHtmlStyle), Box<dyn std::error::Error>> {
    let mut style = SpoolHtmlStyle {
        shift_marks: Some(ShiftMarkView::Dim),
        sbcs: Some(SpoolSbcsToggle {
            host: SbcsReading::Latin,
            initial: None,
        }),
        font: None,
    };
    let pages = match kind {
        "main" => {
            let bytes = [
                0x81, 0xc1, 0xc2, 0x15, 0x2b, 0xfd, 4, 2, 0x20, 0x20, 0xc1, 0xc2, 0x15, 0x2b, 0xfd,
                4, 2, 8, 0x10, 0x81, 0x82, 0x15, 0x2b, 0xfd, 4, 2, 0x10, 0x10, 0x0e, 0x45, 0x79,
                0x0f, 0x0d, 0x81, 0x0c, 0xc1, 0xc2, 0x15, 0x2b, 0xfd, 4, 2, 0x20, 8, 0x0e, 0x45,
                0x79, 0x0f, 0x0c,
            ];
            let mut pages = ScsDecoder::new(939)?.decode(&bytes)?;
            pages[0].cols = 240;
            let decor = pages[0].decor.get_or_insert_with(|| vec![None; 4]);
            decor[0] = Some(RowDecor {
                h: Some(vec![HRule {
                    x1: 1.5,
                    x2: 4.5,
                    style: RuleStyle {
                        dotted: true,
                        weight: RuleWeight::Bold,
                    },
                }]),
                v: Some(vec![VRule {
                    x: 0.5,
                    style: RuleStyle {
                        dotted: false,
                        weight: RuleWeight::Pair,
                    },
                }]),
            });
            pages.push(LogicalPage::default());
            pages
        }
        "reading-width" => {
            style = SpoolHtmlStyle {
                sbcs: Some(SpoolSbcsToggle {
                    host: SbcsReading::Latin,
                    initial: None,
                }),
                ..SpoolHtmlStyle::default()
            };
            let mut pages = ScsDecoder::new(37)?.decode(&[0xb5, 0x81, 0x82])?;
            pages[0].cols = 240;
            pages
        }
        "width-mismatch" => {
            style = SpoolHtmlStyle::default();
            ScsDecoder::new(37)?.decode(&[181; 200])?
        }
        "raw-paint" => vec![LogicalPage {
            rows: 1,
            cols: 1,
            lines: vec![String::new()],
            paint: Some(vec![Some(PaintRow {
                glyphs: vec![
                    PaintGlyph {
                        x: 240.0,
                        text: 'a',
                        raw: Some(129),
                        columns: GlyphColumns::Sbcs1,
                        scale_x: FontScale::Half,
                        scale_y: FontScale::Double,
                        origin: VerticalOrigin::FontTop,
                    },
                    PaintGlyph {
                        x: 242.0,
                        text: '\u{2000b}',
                        raw: None,
                        columns: GlyphColumns::Dbcs2,
                        scale_x: FontScale::Normal,
                        scale_y: FontScale::Normal,
                        origin: VerticalOrigin::Baseline,
                    },
                ],
            })]),
            ..LogicalPage::default()
        }],
        _ => return Err("unknown fixed fixture".into()),
    };
    Ok((pages, style))
}
/// 明示pathへ保存する。未知fixture/余分な引数では出力へ触れない。
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let output = args.next().ok_or("output path required")?;
    let kind = args.next();
    let kind = kind
        .as_deref()
        .map(|k| k.to_str().ok_or("invalid fixture name"))
        .transpose()?
        .unwrap_or("main");
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let (pages, style) = fixture(kind)?;
    let meta = SpoolHtmlMeta {
        title: Some("SCS 合成描画".to_owned()),
        note: Some("synthetic only".to_owned()),
        ..SpoolHtmlMeta::default()
    };
    let html = render_spool_html(&pages, &meta, &style)?;
    std::fs::write(output, html)?;
    Ok(())
}
fn main() {
    if run().is_err() {
        eprintln!(
            "SCS synthetic HTML fixture failed (output path and optional fixed fixture name required)"
        );
        std::process::exit(1);
    }
}
