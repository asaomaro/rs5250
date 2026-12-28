//! Keep rendered artifacts bounded so the registry can evict a whole report at once.
use super::{
    os_print::{effective_print_timeout, print_pdf_bytes, print_raw_bytes},
    pdf::{PdfOptions, render_scs_pdf_with_options, write_auto_pdf},
};
use crate::settings::SCS_LIMITS;
use axum::body::Bytes;
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::Semaphore,
    time::{self, Duration},
};
use ts5250_scs::{
    model::LogicalPage,
    report_line::SbcsReading,
    spool_html::{
        SpoolHtmlMeta, SpoolHtmlStyle, SpoolSbcsToggle, render_spool_html_with_limits,
    },
};
use ts5250_tn5250::printer::{
    client::{PrinterJob, PrinterJobReply, PrinterOutputToken},
    core::PrinterJobEnd,
    job::PrinterContent,
};

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Format {
    Scs,
    HostTransformed,
}

#[derive(Clone, Serialize)]
pub(super) struct AutoPdfOutcome {
    pub(super) status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) filename: Option<String>,
}

#[derive(Clone, Serialize)]
pub(super) struct AutoPrintOutcome {
    pub(super) status: &'static str,
}

#[derive(Clone, Serialize)]
pub(super) struct ReportSummary {
    pub(super) id: u64,
    pub(super) format: Format,
    pages: Option<usize>,
    boundary: &'static str,
    truncated: bool,
    pub(super) available: bool,
    pub(super) judgment: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) auto_pdf: Option<AutoPdfOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) auto_print: Option<AutoPrintOutcome>,
}

pub(super) struct ReportContext {
    pub(super) label: String,
    pub(super) host: Option<String>,
    pub(super) session_id: String,
    pub(super) ccsid: u32,
    pub(super) pdf_options: PdfOptions,
}

fn sbcs_toggle_for_ccsid(ccsid: u32) -> Option<SpoolSbcsToggle> {
    let host = match ccsid {
        930 | 5026 => SbcsReading::Kana,
        931 | 939 | 1399 | 5035 => SbcsReading::Latin,
        _ => return None,
    };
    Some(SpoolSbcsToggle {
        host,
        initial: None,
    })
}

fn format_utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    // Civil date from Unix epoch days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

pub(super) struct Report {
    pub(super) summary: ReportSummary,
    pub(super) artifact: Option<Bytes>,
    pub(super) pdf: Option<Bytes>,
    pub(super) pages: Option<Arc<Vec<LogicalPage>>>,
    pub(super) token: Option<PrinterOutputToken>,
}

impl Report {
    pub(super) async fn prepare(
        job: PrinterJob,
        context: ReportContext,
        rendering: Arc<Semaphore>,
        auto_pdf_target: Option<(PathBuf, String)>,
        auto_print_printer: Option<String>,
        cancelled: Arc<AtomicBool>,
    ) -> Self {
        let (judgment, token) = match job.reply {
            PrinterJobReply::Flushed => ("flushed", None),
            PrinterJobReply::Awaiting(token) => ("awaiting", Some(token)),
        };
        let is_eoj = matches!(job.decoded.end, PrinterJobEnd::EndOfJob);
        let boundary = match job.decoded.end {
            PrinterJobEnd::EndOfJob => "eoj",
            PrinterJobEnd::Cleared => "clear",
        };
        let job_id = job.id.get();
        let print_timeout = effective_print_timeout();
        let (format, pages, truncated, artifact, pdf, retained_pages, auto_pdf, auto_print) = match job.decoded.content {
            PrinterContent::Scs {
                pages,
                truncated_tail,
                ..
            } => {
                let count = pages.len();
                let shared_pages = Arc::new(pages);
                let need_auto =
                    is_eoj && (auto_pdf_target.is_some() || auto_print_printer.is_some());
                let pdf_pages = if need_auto {
                    Some(shared_pages.clone())
                } else {
                    None
                };
                let render_pages = shared_pages.clone();
                let html_meta = SpoolHtmlMeta {
                    title: Some(format!("{} - Job {job_id}", context.label)),
                    host: context.host,
                    session_id: Some(context.session_id),
                    spool_id: Some(format!("job-{job_id}")),
                    captured_at: Some(format_utc_now()),
                    note: None,
                };
                let html_style = SpoolHtmlStyle {
                    sbcs: sbcs_toggle_for_ccsid(context.ccsid),
                    ..SpoolHtmlStyle::default()
                };
                let pdf_options_preview = context.pdf_options.clone();
                let pdf_options_auto = context.pdf_options;
                let html_fut = async {
                    match rendering.try_acquire_owned() {
                        Ok(permit) => {
                            let render = tokio::task::spawn_blocking(move || {
                                // A delayed renderer still owns its CPU slot after the report times out.
                                let _permit = permit;
                                let html = render_spool_html_with_limits(
                                    &render_pages,
                                    &html_meta,
                                    &html_style,
                                    SCS_LIMITS,
                                )
                                .ok()
                                .map(|html| Bytes::from(html.into_bytes().into_boxed_slice()));
                                let pdf = render_scs_pdf_with_options(
                                    &render_pages,
                                    &pdf_options_preview,
                                )
                                .ok()
                                .map(|bytes| Bytes::from(bytes.into_boxed_slice()));
                                (html, pdf)
                            });
                            time::timeout(Duration::from_secs(2), render)
                                .await
                                .ok()
                                .and_then(Result::ok)
                                .unwrap_or((None, None))
                        }
                        Err(_) => (None, None),
                    }
                };
                // Run auto-PDF and/or auto-print in an isolated spawn_blocking so PDF is rendered once.
                let auto_fut = async {
                    let Some(pdf_pages) = pdf_pages else {
                        return (None, None);
                    };
                    let has_pdf = auto_pdf_target.is_some();
                    let has_print = auto_print_printer.is_some();
                    let result = tokio::task::spawn_blocking(move || {
                        let Ok(bytes) =
                            render_scs_pdf_with_options(&pdf_pages, &pdf_options_auto)
                        else {
                            let pdf_out = has_pdf.then_some(AutoPdfOutcome {
                                status: "failed",
                                filename: None,
                            });
                            let print_out =
                                has_print.then_some(AutoPrintOutcome { status: "failed" });
                            return (pdf_out, print_out);
                        };
                        let mut pdf_failed = false;
                        let pdf_out =
                            auto_pdf_target.map(|(dir, session_id)| {
                                match write_auto_pdf(&dir, &session_id, job_id, &bytes, &cancelled)
                                {
                                    Ok(filename) => AutoPdfOutcome {
                                        status: "written",
                                        filename: Some(filename),
                                    },
                                    Err(_) => {
                                        pdf_failed = true;
                                        AutoPdfOutcome {
                                            status: "failed",
                                            filename: None,
                                        }
                                    }
                                }
                            });
                        let print_out = auto_print_printer.map(|printer| {
                            if pdf_failed {
                                // Short-circuit OS printing when auto-PDF archiving failed.
                                return AutoPrintOutcome { status: "failed" };
                            }
                            match print_pdf_bytes(&printer, &bytes, &cancelled, print_timeout) {
                                Ok(()) => AutoPrintOutcome { status: "printed" },
                                Err(_) => AutoPrintOutcome { status: "failed" },
                            }
                        });
                        (pdf_out, print_out)
                    })
                    .await;
                    match result {
                        Ok(outcomes) => outcomes,
                        Err(_) => (
                            has_pdf.then_some(AutoPdfOutcome {
                                status: "failed",
                                filename: None,
                            }),
                            has_print.then_some(AutoPrintOutcome { status: "failed" }),
                        ),
                    }
                };
                let ((artifact, pdf), (auto_pdf, auto_print)) = tokio::join!(html_fut, auto_fut);
                let pdf = if artifact.is_some() { pdf } else { None };
                let retained = artifact.is_some().then_some(shared_pages);
                (
                    Format::Scs,
                    Some(count),
                    truncated_tail,
                    artifact,
                    pdf,
                    retained,
                    auto_pdf,
                    auto_print,
                )
            }
            PrinterContent::HostTransformed { bytes } => {
                let raw_artifact = Bytes::from(bytes.into_boxed_slice());
                let auto_print = if is_eoj {
                    if let Some(printer) = auto_print_printer {
                        let raw_for_lp = raw_artifact.clone();
                        let res = tokio::task::spawn_blocking(move || {
                            print_raw_bytes(&printer, &raw_for_lp, &cancelled, print_timeout)
                        })
                        .await;
                        Some(match res {
                            Ok(Ok(())) => AutoPrintOutcome { status: "printed" },
                            _ => AutoPrintOutcome { status: "failed" },
                        })
                    } else {
                        None
                    }
                } else {
                    None
                };
                (
                    Format::HostTransformed,
                    None,
                    false,
                    Some(raw_artifact),
                    None,
                    None,
                    None,
                    auto_print,
                )
            }
        };
        Self {
            summary: ReportSummary {
                id: job_id,
                format,
                pages,
                boundary,
                truncated,
                available: artifact.is_some(),
                judgment,
                auto_pdf,
                auto_print,
            },
            artifact,
            pdf,
            pages: retained_pages,
            token,
        }
    }

    pub(super) fn bytes(&self) -> usize {
        self.artifact.as_ref().map_or(0, Bytes::len) + self.pdf.as_ref().map_or(0, Bytes::len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sbcs_toggle_for_ccsid_covers_kana_and_latin_japanese_ccsids() {
        for ccsid in [930, 5026] {
            let toggle = sbcs_toggle_for_ccsid(ccsid).expect("kana toggle");
            assert_eq!(toggle.host, SbcsReading::Kana);
            assert!(toggle.initial.is_none());
        }
        for ccsid in [931, 939, 1399, 5035] {
            let toggle = sbcs_toggle_for_ccsid(ccsid).expect("latin toggle");
            assert_eq!(toggle.host, SbcsReading::Latin);
            assert!(toggle.initial.is_none());
        }
        for ccsid in [37, 500, 1140] {
            assert!(sbcs_toggle_for_ccsid(ccsid).is_none());
        }
    }
}
