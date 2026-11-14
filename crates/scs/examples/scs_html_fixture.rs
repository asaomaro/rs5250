//! native検証用の固定合成artifact。保存段だけ明示的にUSV/UTF8化する。
use ts5250_scs::{
    SbcsReading, ScsDecoder, ShiftMarkView, SpoolHtmlMeta, SpoolHtmlStyle, SpoolSbcsToggle,
    model::*, render_spool_html,
};
/// 同じrendererへ、通常/旧glyphのみ/paintのみの独立した入力を渡す（D24）。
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
            // paintの無い旧形式行を混ぜ、wide箱の幅補正とraw読みを独立に観測する。
            pages[0].cols = 240;
            pages[0].lines.push(vec![]);
            pages[0].rows += 1;
            pages[0].raw.as_mut().unwrap().push(vec![]);
            pages[0].shifts.as_mut().unwrap().push(vec![]);
            pages[0].paint.as_mut().unwrap().push(None);
            let decor = pages[0].decor.get_or_insert_with(|| vec![None; 4]);
            decor.resize(4, None);
            decor.push(Some(RowDecor {
                glyphs: Some(vec![
                    OverGlyph {
                        x: 2.0,
                        text: "漢".encode_utf16().collect(),
                        scale: 0.5,
                        raw: None,
                    },
                    OverGlyph {
                        x: 0.0,
                        text: vec![97],
                        scale: 1.0,
                        raw: Some(129),
                    },
                ]),
                ..RowDecor::default()
            }));
            pages.push(LogicalPage::default());
            pages
        }
        "width-mismatch" => {
            style = SpoolHtmlStyle::default();
            ScsDecoder::new(37)?.decode(&[181; 200])?
        }
        "raw-legacy" => {
            style.sbcs.as_mut().unwrap().initial = Some(SbcsReading::Kana);
            vec![LogicalPage {
                rows: 1,
                cols: 1,
                lines: vec![vec![]],
                decor: Some(vec![Some(RowDecor {
                    glyphs: Some(vec![OverGlyph {
                        x: 0.0,
                        text: vec![97],
                        scale: 0.5,
                        raw: Some(129),
                    }]),
                    ..RowDecor::default()
                })]),
                ..LogicalPage::default()
            }]
        }
        "raw-paint" => vec![LogicalPage {
            rows: 1,
            cols: 1,
            lines: vec![vec![]],
            paint: Some(vec![Some(PaintRow {
                glyphs: vec![PaintGlyph {
                    x: 240.0,
                    text: vec![97],
                    raw: Some(129),
                    columns: GlyphColumns::Sbcs1,
                    scale_x: FontScale::Half,
                    scale_y: FontScale::Double,
                    origin: VerticalOrigin::FontTop,
                }],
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
        title: Some("SCS 合成描画".encode_utf16().collect()),
        note: Some("synthetic only".encode_utf16().collect()),
        ..SpoolHtmlMeta::default()
    };
    let units = render_spool_html(&pages, &meta, &style)?;
    std::fs::write(output, String::from_utf16_lossy(&units))?;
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
