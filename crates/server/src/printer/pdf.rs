//! Pure-Rust PDF 1.4 renderer and non-clobbering atomic publisher for trusted auto-PDF directories.

use std::{
    fmt::Write as _,
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};
use ts5250_scs::model::{LogicalPage, RuleStyle, RuleWeight, VerticalOrigin};

const MAX_PDF_PAGES: usize = 256;
const MAX_LINE_CHARS: usize = 4096;
pub(super) const MAX_PDF_BYTES: usize = 4 * 1024 * 1024;
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PdfOptions {
    pub page_size: Option<String>,
    pub font_size: Option<f32>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PdfError {
    TooLarge,
    UntrustedDirectory,
    Cancelled,
    Io,
}

struct TempFileGuard {
    path: Option<PathBuf>,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn path(&self) -> &Path {
        self.path.as_deref().unwrap_or_else(|| Path::new(""))
    }

    fn cleanup(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn push_checked(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), PdfError> {
    if out.len().saturating_add(bytes.len()) > MAX_PDF_BYTES {
        return Err(PdfError::TooLarge);
    }
    out.extend_from_slice(bytes);
    Ok(())
}

fn escape_pdf_literal(line: &str) -> String {
    let mut out = String::with_capacity(line.len().min(MAX_LINE_CHARS) + 4);
    for ch in line.chars().take(MAX_LINE_CHARS) {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            ' '..='~' => out.push(ch),
            '\u{00A0}'..='\u{00FF}' => {
                let _ = write!(&mut out, "\\{:03o}", ch as u32);
            }
            _ => out.push('?'),
        }
    }
    out
}

fn encode_utf16be_hex(line: &str) -> String {
    let mut out = String::with_capacity(line.len().min(MAX_LINE_CHARS) * 4 + 2);
    for ch in line.chars().take(MAX_LINE_CHARS) {
        let mut units = [0u16; 2];
        for unit in ch.encode_utf16(&mut units) {
            let _ = write!(&mut out, "{unit:04X}");
        }
    }
    out
}

fn resolve_page_dimensions(page_size: Option<&str>, cols: u32) -> (u32, u32, bool) {
    let landscape = cols > 80;
    let base = match page_size
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("a3") => (842, 1191),
        Some("b4") => (729, 1032),
        Some("b5") => (516, 729),
        Some("letter") => (612, 792),
        Some("legal") => (612, 1008),
        Some("a4") | Some("auto") | None | _ => (595, 842),
    };
    if landscape {
        (base.1, base.0, true)
    } else {
        (base.0, base.1, false)
    }
}

fn write_rule_style(stream: &mut String, style: RuleStyle) {
    let width = match style.weight {
        RuleWeight::Thin | RuleWeight::Pair => "0.5",
        RuleWeight::Bold => "1.2",
    };
    if style.dotted {
        let _ = writeln!(stream, "{width} w [1 2] 0 d");
    } else {
        let _ = writeln!(stream, "{width} w [] 0 d");
    }
}

/// Render decoded SCS `LogicalPage`s into a bounded, valid PDF 1.4 byte vector using default options.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn render_scs_pdf(pages: &[LogicalPage]) -> Result<Vec<u8>, PdfError> {
    render_scs_pdf_with_options(pages, &PdfOptions::default())
}

/// Render decoded SCS `LogicalPage`s into a bounded, valid PDF 1.4 byte vector.
/// Pure-ASCII lines use Type1 `/Courier` (`/F1`); lines containing non-ASCII / Japanese DBCS
/// characters use a Type0 CIDFontType0 (`/F2`, `HeiseiKakuGo-W5` / `UniJIS-UTF16-H`) with
/// UTF-16BE hex strings so Japanese text is preserved without `?` replacement.
pub fn render_scs_pdf_with_options(
    pages: &[LogicalPage],
    options: &PdfOptions,
) -> Result<Vec<u8>, PdfError> {
    if pages.len() > MAX_PDF_PAGES {
        return Err(PdfError::TooLarge);
    }
    let fallback = [LogicalPage::default()];
    let active_pages: &[LogicalPage] = if pages.is_empty() { &fallback } else { pages };

    let mut out = Vec::with_capacity(4096);
    push_checked(&mut out, b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n")?;

    let page_count = active_pages.len();
    // Objects 1=Catalog, 2=Pages, 3=Type1 Courier (/F1), 4=Type0 Unicode CJK (/F2),
    // 5=CIDFontType0 descendant, 6=FontDescriptor. Page objects start at 7.
    let base_page_obj = 7;
    let total_objects = (base_page_obj - 1) + page_count * 2;
    let mut offsets = vec![0usize; total_objects + 1];

    // 1 0 obj: Catalog
    offsets[1] = out.len();
    push_checked(
        &mut out,
        b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
    )?;

    // 2 0 obj: Pages
    offsets[2] = out.len();
    let mut kids = String::new();
    for i in 0..page_count {
        let page_obj = base_page_obj + i * 2;
        let _ = write!(&mut kids, "{page_obj} 0 R ");
    }
    let pages_obj =
        format!("2 0 obj\n<< /Type /Pages /Kids [ {kids}] /Count {page_count} >>\nendobj\n");
    push_checked(&mut out, pages_obj.as_bytes())?;

    // 3 0 obj: Standard Type1 Courier Font (/F1 for ASCII / Latin-1)
    offsets[3] = out.len();
    push_checked(
        &mut out,
        b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>\nendobj\n",
    )?;

    // 4 0 obj: Type0 Unicode Japanese Font (/F2 for DBCS/CJK lines)
    offsets[4] = out.len();
    push_checked(
        &mut out,
        b"4 0 obj\n<< /Type /Font /Subtype /Type0 /BaseFont /HeiseiKakuGo-W5 /Encoding /UniJIS-UTF16-H /DescendantFonts [ 5 0 R ] >>\nendobj\n",
    )?;

    // 5 0 obj: CIDFontType0 descendant with Adobe-Japan1 half-width /W array for ASCII (1..95) & half-width Katakana (231..632)
    offsets[5] = out.len();
    push_checked(
        &mut out,
        b"5 0 obj\n<< /Type /Font /Subtype /CIDFontType0 /BaseFont /HeiseiKakuGo-W5 /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 6 >> /DW 1000 /W [ 1 95 500 231 632 500 ] /FontDescriptor 6 0 R >>\nendobj\n",
    )?;

    // 6 0 obj: FontDescriptor
    offsets[6] = out.len();
    push_checked(
        &mut out,
        b"6 0 obj\n<< /Type /FontDescriptor /FontName /HeiseiKakuGo-W5 /Flags 4 /FontBBox [-92 -250 1010 922] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 737 /StemV 93 >>\nendobj\n",
    )?;

    for (i, page) in active_pages.iter().enumerate() {
        let page_obj_id = base_page_obj + i * 2;
        let content_obj_id = page_obj_id + 1;
        let (width, height, landscape) =
            resolve_page_dimensions(options.page_size.as_deref(), page.cols);
        let margin: f32 = 24.0;
        let usable_height: f32 = (height as f32) - margin * 2.0;
        let (font_size, leading) = if let Some(override_size) = options
            .font_size
            .filter(|fs| fs.is_finite() && *fs > 0.0)
        {
            let fs = override_size.clamp(4.0, 36.0);
            let ld = (fs * 1.15).max(fs + 1.0);
            (fs, ld)
        } else {
            let base_leading: f32 = if landscape { 8.4 } else { 10.5 };
            let leading: f32 = if page.lines.len() > 1 {
                base_leading.min(usable_height / (page.lines.len() as f32))
            } else {
                base_leading
            };
            let base_font: f32 = if landscape { 8.0 } else { 9.5 };
            let font_size: f32 = base_font.min(leading * 0.92).max(5.0);
            (font_size, leading)
        };
        let start_y: f32 = (height as f32) - margin - font_size;
        let char_w: f32 = font_size * 0.6;

        let mut stream = String::with_capacity(256);

        // Render SCS DGL grid rules behind text.
        if let Some(decor_rows) = &page.decor {
            let mut has_rules = false;
            for (row_idx, row_decor) in decor_rows.iter().enumerate() {
                let Some(decor) = row_decor else { continue };
                let row_y = start_y - (row_idx as f32) * leading;
                let y_bot = row_y - font_size * 0.2;
                let y_top = y_bot + leading;
                if let Some(h_rules) = &decor.h {
                    for rule in h_rules {
                        if !rule.x1.is_finite() || !rule.x2.is_finite() {
                            continue;
                        }
                        if out.len().saturating_add(stream.len()) > MAX_PDF_BYTES {
                            return Err(PdfError::TooLarge);
                        }
                        if !has_rules {
                            stream.push_str("q\n");
                            has_rules = true;
                        }
                        let x1 = margin + (rule.x1 as f32) * char_w;
                        let x2 = margin + (rule.x2 as f32) * char_w;
                        write_rule_style(&mut stream, rule.style);
                        match rule.style.weight {
                            RuleWeight::Pair => {
                                let _ = writeln!(
                                    &mut stream,
                                    "{x1:.2} {y_bot:.2} m {x2:.2} {y_bot:.2} l S"
                                );
                                let y2 = y_bot - 1.2;
                                let _ = writeln!(
                                    &mut stream,
                                    "{x1:.2} {y2:.2} m {x2:.2} {y2:.2} l S"
                                );
                            }
                            RuleWeight::Thin | RuleWeight::Bold => {
                                let _ = writeln!(
                                    &mut stream,
                                    "{x1:.2} {y_bot:.2} m {x2:.2} {y_bot:.2} l S"
                                );
                            }
                        }
                    }
                }
                if let Some(v_rules) = &decor.v {
                    for rule in v_rules {
                        if !rule.x.is_finite() {
                            continue;
                        }
                        if out.len().saturating_add(stream.len()) > MAX_PDF_BYTES {
                            return Err(PdfError::TooLarge);
                        }
                        if !has_rules {
                            stream.push_str("q\n");
                            has_rules = true;
                        }
                        let x = margin + (rule.x as f32) * char_w;
                        write_rule_style(&mut stream, rule.style);
                        match rule.style.weight {
                            RuleWeight::Pair => {
                                let _ = writeln!(
                                    &mut stream,
                                    "{x:.2} {y_top:.2} m {x:.2} {y_bot:.2} l S"
                                );
                                let x2 = x + 1.2;
                                let _ = writeln!(
                                    &mut stream,
                                    "{x2:.2} {y_top:.2} m {x2:.2} {y_bot:.2} l S"
                                );
                            }
                            RuleWeight::Thin | RuleWeight::Bold => {
                                let _ = writeln!(
                                    &mut stream,
                                    "{x:.2} {y_top:.2} m {x:.2} {y_bot:.2} l S"
                                );
                            }
                        }
                    }
                }
            }
            if has_rules {
                stream.push_str("Q\n");
            }
        }

        let mut active_font = 1u8;
        let mut prev_used_paint = false;
        let _ = writeln!(
            &mut stream,
            "BT\n/F1 {font_size:.2} Tf\n{leading:.2} TL\n24 {start_y:.2} Td"
        );
        for (line_idx, line) in page.lines.iter().enumerate() {
            if out.len().saturating_add(stream.len()) > MAX_PDF_BYTES {
                return Err(PdfError::TooLarge);
            }
            let paint_row = page
                .paint
                .as_ref()
                .and_then(|rows| rows.get(line_idx))
                .and_then(Option::as_ref)
                .filter(|row| !row.glyphs.is_empty());

            if let Some(paint_row) = paint_row {
                let row_y = start_y - (line_idx as f32) * leading;
                for glyph in paint_row.glyphs.iter().take(MAX_LINE_CHARS) {
                    if !glyph.x.is_finite() {
                        continue;
                    }
                    if out.len().saturating_add(stream.len()) > MAX_PDF_BYTES {
                        return Err(PdfError::TooLarge);
                    }
                    let ch = glyph.text;
                    let use_unicode = (ch as u32) > 0xFF;
                    let target_font = if use_unicode { 2u8 } else { 1u8 };
                    if target_font != active_font {
                        let _ = writeln!(&mut stream, "/F{target_font} {font_size:.2} Tf");
                        active_font = target_font;
                    }
                    let sx = glyph.scale_x.as_f64() as f32;
                    let sy = glyph.scale_y.as_f64() as f32;
                    let gx = margin + (glyph.x as f32) * char_w;
                    let gy = match glyph.origin {
                        VerticalOrigin::Baseline => row_y,
                        VerticalOrigin::FontTop => row_y - font_size * (sy - 1.0),
                    };
                    let mut buf = [0u8; 4];
                    let s = ch.encode_utf8(&mut buf);
                    if use_unicode {
                        let hex = encode_utf16be_hex(s);
                        let _ = writeln!(
                            &mut stream,
                            "{sx:.2} 0 0 {sy:.2} {gx:.2} {gy:.2} Tm <{hex}> Tj"
                        );
                    } else {
                        let escaped = escape_pdf_literal(s);
                        let _ = writeln!(
                            &mut stream,
                            "{sx:.2} 0 0 {sy:.2} {gx:.2} {gy:.2} Tm ({escaped}) Tj"
                        );
                    }
                }
                prev_used_paint = true;
            } else {
                let use_unicode = !line.chars().all(|c| (c as u32) <= 0xFF);
                let target_font = if use_unicode { 2u8 } else { 1u8 };
                if target_font != active_font {
                    let _ = writeln!(&mut stream, "/F{target_font} {font_size:.2} Tf");
                    active_font = target_font;
                }
                if prev_used_paint {
                    let row_y = start_y - (line_idx as f32) * leading;
                    let _ = write!(&mut stream, "1 0 0 1 {margin:.2} {row_y:.2} Tm ");
                    prev_used_paint = false;
                } else if line_idx > 0 {
                    stream.push_str("T* ");
                }
                if use_unicode {
                    let hex = encode_utf16be_hex(line);
                    let _ = writeln!(&mut stream, "<{hex}> Tj");
                } else {
                    let escaped = escape_pdf_literal(line);
                    let _ = writeln!(&mut stream, "({escaped}) Tj");
                }
            }
        }
        stream.push_str("ET\n");

        offsets[page_obj_id] = out.len();
        let page_obj = format!(
            "{page_obj_id} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {content_obj_id} 0 R >>\nendobj\n"
        );
        push_checked(&mut out, page_obj.as_bytes())?;

        offsets[content_obj_id] = out.len();
        let header = format!(
            "{content_obj_id} 0 obj\n<< /Length {} >>\nstream\n",
            stream.len()
        );
        push_checked(&mut out, header.as_bytes())?;
        push_checked(&mut out, stream.as_bytes())?;
        push_checked(&mut out, b"endstream\nendobj\n")?;
    }

    let xref_offset = out.len();
    let mut xref = String::new();
    let _ = writeln!(&mut xref, "xref\n0 {}", total_objects + 1);
    xref.push_str("0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        let _ = writeln!(&mut xref, "{offset:010} 00000 n ");
    }
    let _ = writeln!(
        &mut xref,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF",
        total_objects + 1
    );
    push_checked(&mut out, xref.as_bytes())?;
    Ok(out)
}

fn validate_trusted_dir(dir: &Path) -> Result<(), PdfError> {
    if !dir.is_absolute() {
        return Err(PdfError::UntrustedDirectory);
    }
    for component in dir.components() {
        if matches!(component, Component::ParentDir | Component::CurDir) {
            return Err(PdfError::UntrustedDirectory);
        }
    }
    let meta = fs::symlink_metadata(dir).map_err(|_| PdfError::UntrustedDirectory)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(PdfError::UntrustedDirectory);
    }
    let canonical = fs::canonicalize(dir).map_err(|_| PdfError::UntrustedDirectory)?;
    if canonical != dir {
        return Err(PdfError::UntrustedDirectory);
    }
    Ok(())
}

fn sanitize_session_stem(session_id: &str) -> String {
    let cleaned: String = session_id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
        .take(48)
        .collect();
    if cleaned.is_empty() {
        "printer".to_string()
    } else {
        cleaned
    }
}

/// Write `pdf` atomically into a verified trusted directory without ever overwriting existing files.
/// Returns only the published basename (never the full filesystem path).
pub(super) fn write_auto_pdf(
    dir: &Path,
    session_id: &str,
    job_id: u64,
    pdf: &[u8],
    cancelled: &AtomicBool,
) -> Result<String, PdfError> {
    if cancelled.load(Ordering::SeqCst) {
        return Err(PdfError::Cancelled);
    }
    validate_trusted_dir(dir)?;

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = dir.join(format!(".rs5250-pdf-tmp-{}-{seq}.part", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .map_err(|_| PdfError::Io)?;
    let mut guard = TempFileGuard::new(tmp_path);
    file.write_all(pdf).map_err(|_| PdfError::Io)?;
    file.sync_all().map_err(|_| PdfError::Io)?;
    drop(file);

    if cancelled.load(Ordering::SeqCst) {
        return Err(PdfError::Cancelled);
    }

    let stem = sanitize_session_stem(session_id);
    for suffix in 0u32..100 {
        let filename = if suffix == 0 {
            format!("{stem}-job-{job_id}.pdf")
        } else {
            format!("{stem}-job-{job_id}-{suffix}.pdf")
        };
        let dest = dir.join(&filename);
        match fs::hard_link(guard.path(), &dest) {
            Ok(()) => {
                guard.cleanup();
                return Ok(filename);
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(PdfError::Io),
        }
    }
    Err(PdfError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn canonical_temp_dir() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = fs::canonicalize(tmp.path()).unwrap();
        (tmp, dir)
    }

    #[test]
    fn render_scs_pdf_produces_valid_structure_and_enforces_limit() {
        let page = LogicalPage {
            rows: 66,
            cols: 80,
            lines: vec![
                "INVOICE (001) \\ TEST".to_string(),
                "AMOUNT: 123.45".to_string(),
            ],
            ..LogicalPage::default()
        };
        let pdf = render_scs_pdf(&[page]).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4\n"));
        assert!(text.contains("/BaseFont /Courier"));
        assert!(text.contains("/BaseFont /HeiseiKakuGo-W5"));
        assert!(text.contains("(INVOICE \\(001\\) \\\\ TEST) Tj"));
        assert!(text.contains("T* (AMOUNT: 123.45) Tj"));
        assert!(text.contains("\nxref\n0 9\n"));
        assert!(text.ends_with("%%EOF\n"));

        // Non-ASCII / Japanese DBCS lines use /F2 UTF-16BE hex strings instead of '?'
        let jp_page = LogicalPage {
            rows: 66,
            cols: 80,
            lines: vec!["請求書 日本語テスト".to_string()],
            ..LogicalPage::default()
        };
        let jp_pdf = render_scs_pdf(&[jp_page]).unwrap();
        let jp_text = String::from_utf8_lossy(&jp_pdf);
        assert!(jp_text.contains("/F2 9.50 Tf"));
        assert!(jp_text.contains("/W [ 1 95 500 231 632 500 ]"));
        assert!(jp_text.contains("<8ACB6C4266F8002065E5672C8A9E30C630B930C8> Tj"));
        assert!(!jp_text.contains("???"));

        // Over page limit rejected
        let too_many = vec![LogicalPage::default(); MAX_PDF_PAGES + 1];
        assert_eq!(render_scs_pdf(&too_many), Err(PdfError::TooLarge));
    }

    #[test]
    fn render_scs_pdf_with_options_supports_page_sizes_font_size_and_long_lines() {
        let long_line = "A".repeat(400);
        let page = LogicalPage {
            rows: 66,
            cols: 80,
            lines: vec![long_line.clone()],
            ..LogicalPage::default()
        };

        let letter_pdf = render_scs_pdf_with_options(
            std::slice::from_ref(&page),
            &PdfOptions {
                page_size: Some("Letter".to_string()),
                font_size: Some(12.0),
            },
        )
        .unwrap();
        let letter_text = String::from_utf8_lossy(&letter_pdf);
        assert!(letter_text.starts_with("%PDF-1.4\n"));
        assert!(letter_text.contains("/MediaBox [0 0 612 792]"));
        assert!(letter_text.contains("/F1 12.00 Tf"));
        assert!(letter_text.contains(&format!("({long_line}) Tj")));
        assert!(letter_text.ends_with("%%EOF\n"));

        let a3_pdf = render_scs_pdf_with_options(
            std::slice::from_ref(&page),
            &PdfOptions {
                page_size: Some("A3".to_string()),
                font_size: None,
            },
        )
        .unwrap();
        let a3_text = String::from_utf8_lossy(&a3_pdf);
        assert!(a3_text.contains("/MediaBox [0 0 842 1191]"));

        let wide_page = LogicalPage {
            rows: 66,
            cols: 132,
            lines: vec!["WIDE".to_string()],
            ..LogicalPage::default()
        };
        let auto_landscape = render_scs_pdf_with_options(
            &[wide_page],
            &PdfOptions {
                page_size: Some("auto".to_string()),
                font_size: None,
            },
        )
        .unwrap();
        let auto_text = String::from_utf8_lossy(&auto_landscape);
        assert!(auto_text.contains("/MediaBox [0 0 842 595]"));
    }

    #[test]
    fn render_scs_pdf_emits_decor_grid_rules() {
        use ts5250_scs::model::{HRule, RowDecor, RuleStyle, RuleWeight, VRule};

        let page = LogicalPage {
            rows: 66,
            cols: 80,
            lines: vec!["HEADER".to_string(), "ROW1".to_string()],
            decor: Some(vec![
                Some(RowDecor {
                    h: Some(vec![HRule {
                        x1: 0.0,
                        x2: 20.0,
                        style: RuleStyle {
                            dotted: false,
                            weight: RuleWeight::Thin,
                        },
                    }]),
                    v: Some(vec![VRule {
                        x: 10.0,
                        style: RuleStyle {
                            dotted: true,
                            weight: RuleWeight::Bold,
                        },
                    }]),
                }),
                None,
            ]),
            ..LogicalPage::default()
        };

        let pdf = render_scs_pdf(&[page]).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4\n"));
        assert!(text.contains("0.5 w [] 0 d\n"));
        assert!(text.contains("1.2 w [1 2] 0 d\n"));
        assert!(text.contains(" m ") && text.contains(" l S\n"));
        assert!(text.ends_with("%%EOF\n"));
    }

    #[test]
    fn render_scs_pdf_emits_paint_overprints_and_scaling() {
        use ts5250_scs::model::{FontScale, GlyphColumns, PaintGlyph, PaintRow, VerticalOrigin};

        let page = LogicalPage {
            rows: 66,
            cols: 80,
            lines: vec!["A".to_string(), "NEXT".to_string()],
            paint: Some(vec![
                Some(PaintRow {
                    glyphs: vec![
                        PaintGlyph {
                            x: 0.0,
                            text: 'A',
                            raw: Some(0xC1),
                            columns: GlyphColumns::Sbcs1,
                            scale_x: FontScale::Double,
                            scale_y: FontScale::Normal,
                            origin: VerticalOrigin::Baseline,
                        },
                        PaintGlyph {
                            x: 0.0,
                            text: '_',
                            raw: Some(0x6D),
                            columns: GlyphColumns::Sbcs1,
                            scale_x: FontScale::Double,
                            scale_y: FontScale::Normal,
                            origin: VerticalOrigin::Baseline,
                        },
                    ],
                }),
                None,
            ]),
            ..LogicalPage::default()
        };

        let pdf = render_scs_pdf(&[page]).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4\n"));
        assert!(text.contains("2.00 0 0 1.00 24.00 "));
        assert!(text.contains(" Tm (A) Tj\n"));
        assert!(text.contains(" Tm (_) Tj\n"));
        assert!(text.contains("1 0 0 1 24.00 ") && text.contains(" Tm (NEXT) Tj\n"));
        assert!(text.ends_with("%%EOF\n"));
    }

    #[test]
    fn write_auto_pdf_publishes_without_overwriting_and_respects_cancel() {
        let (_tmp, dir) = canonical_temp_dir();
        let cancel = AtomicBool::new(false);
        let pdf1 = render_scs_pdf(&[LogicalPage {
            lines: vec!["FIRST".to_string()],
            ..LogicalPage::default()
        }])
        .unwrap();
        let pdf2 = render_scs_pdf(&[LogicalPage {
            lines: vec!["SECOND".to_string()],
            ..LogicalPage::default()
        }])
        .unwrap();

        let name1 = write_auto_pdf(&dir, "prt1", 1, &pdf1, &cancel).unwrap();
        assert_eq!(name1, "prt1-job-1.pdf");
        let name2 = write_auto_pdf(&dir, "prt1", 1, &pdf2, &cancel).unwrap();
        assert_eq!(name2, "prt1-job-1-1.pdf");

        // First file must NOT be overwritten
        assert_eq!(fs::read(dir.join(&name1)).unwrap(), pdf1);
        assert_eq!(fs::read(dir.join(&name2)).unwrap(), pdf2);

        // Cancelled write publishes nothing and leaves no .part temp files
        cancel.store(true, Ordering::SeqCst);
        assert_eq!(
            write_auto_pdf(&dir, "prt1", 2, &pdf1, &cancel),
            Err(PdfError::Cancelled)
        );
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn write_auto_pdf_rejects_symlinks_nonexistent_files_and_readonly_dirs() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let (_tmp, dir) = canonical_temp_dir();
        let cancel = AtomicBool::new(false);
        let pdf = render_scs_pdf(&[]).unwrap();

        // Nonexistent directory
        assert_eq!(
            write_auto_pdf(&dir.join("missing"), "prt1", 1, &pdf, &cancel),
            Err(PdfError::UntrustedDirectory)
        );

        // Regular file path
        let reg = dir.join("not-a-dir");
        fs::write(&reg, b"x").unwrap();
        assert_eq!(
            write_auto_pdf(&reg, "prt1", 1, &pdf, &cancel),
            Err(PdfError::UntrustedDirectory)
        );

        // Symlink to valid directory
        let real_sub = dir.join("real");
        fs::create_dir(&real_sub).unwrap();
        let link = dir.join("link");
        symlink(&real_sub, &link).unwrap();
        assert_eq!(
            write_auto_pdf(&link, "prt1", 1, &pdf, &cancel),
            Err(PdfError::UntrustedDirectory)
        );

        // Read-only directory (0555)
        let ro_dir = dir.join("readonly");
        fs::create_dir(&ro_dir).unwrap();
        fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o555)).unwrap();
        assert_eq!(
            write_auto_pdf(&ro_dir, "prt1", 1, &pdf, &cancel),
            Err(PdfError::Io)
        );
        assert_eq!(fs::read_dir(&ro_dir).unwrap().count(), 0);
        let _ = fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o755));
    }
}
