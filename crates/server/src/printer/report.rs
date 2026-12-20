//! Keep rendered artifacts bounded so the registry can evict a whole report at once.
use super::{
    os_print::{effective_print_timeout, print_pdf_bytes, print_raw_bytes},
    pdf::{render_scs_pdf, write_auto_pdf},
};
use crate::settings::SCS_LIMITS;
use axum::body::Bytes;
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};
use tokio::{
    sync::Semaphore,
    time::{self, Duration},
};
use ts5250_scs::spool_html::{SpoolHtmlMeta, SpoolHtmlStyle, render_spool_html_with_limits};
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

pub(super) struct Report {
    pub(super) summary: ReportSummary,
    pub(super) artifact: Option<Bytes>,
    pub(super) pdf: Option<Bytes>,
    pub(super) token: Option<PrinterOutputToken>,
}

impl Report {
    pub(super) async fn prepare(
        job: PrinterJob,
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
        let (format, pages, truncated, artifact, pdf, auto_pdf, auto_print) = match job.decoded.content {
            PrinterContent::Scs {
                pages,
                truncated_tail,
                ..
            } => {
                let count = pages.len();
                let need_auto =
                    is_eoj && (auto_pdf_target.is_some() || auto_print_printer.is_some());
                let pdf_pages = if need_auto { Some(pages.clone()) } else { None };
                let html_fut = async {
                    match rendering.try_acquire_owned() {
                        Ok(permit) => {
                            let render = tokio::task::spawn_blocking(move || {
                                // A delayed renderer still owns its CPU slot after the report times out.
                                let _permit = permit;
                                let html = render_spool_html_with_limits(
                                    &pages,
                                    &SpoolHtmlMeta::default(),
                                    &SpoolHtmlStyle::default(),
                                    SCS_LIMITS,
                                )
                                .ok()
                                .map(|html| Bytes::from(html.into_bytes().into_boxed_slice()));
                                let pdf = render_scs_pdf(&pages)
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
                        let Ok(bytes) = render_scs_pdf(&pdf_pages) else {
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
                (
                    Format::Scs,
                    Some(count),
                    truncated_tail,
                    artifact,
                    pdf,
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
            token,
        }
    }

    pub(super) fn bytes(&self) -> usize {
        self.artifact.as_ref().map_or(0, Bytes::len)
    }
}
