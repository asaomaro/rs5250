//! native検証用の合成artifact。保存段だけ明示的にUSV/UTF8化する。
use ts5250_scs::{
    SbcsReading, ScsDecoder, ShiftMarkView, SpoolHtmlMeta, SpoolHtmlStyle, SpoolSbcsToggle,
    render_spool_html,
};
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let output = args.next().ok_or("output path required")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let bytes = [
        0x81, 0xc1, 0xc2, 0x15, 0x2b, 0xfd, 4, 2, 0x20, 0x20, 0xc1, 0xc2, 0x15, 0x2b, 0xfd, 4, 2,
        8, 0x10, 0x81, 0x82, 0x15, 0x2b, 0xfd, 4, 2, 0x10, 0x10, 0x0e, 0x45, 0x79, 0x0f, 0x0d,
        0x81, 0x0c, 0xc1, 0xc2, 0x15, 0x2b, 0xfd, 4, 2, 0x20, 8, 0x0e, 0x45, 0x79, 0x0f, 0x0c,
    ];
    let pages = ScsDecoder::new(939)?.decode(&bytes)?;
    let meta = SpoolHtmlMeta {
        title: Some("SCS 合成描画".encode_utf16().collect()),
        note: Some("synthetic only".encode_utf16().collect()),
        ..SpoolHtmlMeta::default()
    };
    let style = SpoolHtmlStyle {
        shift_marks: Some(ShiftMarkView::Dim),
        sbcs: Some(SpoolSbcsToggle {
            host: SbcsReading::Latin,
            initial: None,
        }),
        font: None,
    };
    let units = render_spool_html(&pages, &meta, &style)?;
    std::fs::write(output, String::from_utf16_lossy(&units))?;
    Ok(())
}
fn main() {
    if run().is_err() {
        eprintln!("SCS synthetic HTML fixture failed (one writable output path required)");
        std::process::exit(1);
    }
}
