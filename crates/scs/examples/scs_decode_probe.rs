//! 合成/明示stdin専用。本文を診断ログへ複製せず、JSONのstdoutだけへ返す。
use std::io::{Read, Write};
use ts5250_scs::ScsDecoder;
#[path = "../tests/support/projection.rs"]
mod projection;
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let ccsid = args
        .next()
        .ok_or("numeric CCSID required")?
        .parse::<u32>()?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let mut bytes = vec![];
    std::io::stdin()
        .take(64 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    let pages = ScsDecoder::new(ccsid)?.decode(&bytes)?;
    let projected: Vec<_> = pages.iter().map(|p| projection::page(p, true)).collect();
    serde_json::to_writer(std::io::stdout().lock(), &projected)?;
    std::io::stdout().write_all(b"\n")?;
    Ok(())
}
fn main() {
    if run().is_err() {
        eprintln!("SCS probe failed (numeric CCSID and bounded valid input required)");
        std::process::exit(1);
    }
}
