//! Keep rendered artifacts bounded so the registry can evict a whole report at once.
use super::pdf::{render_scs_pdf, write_auto_pdf};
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
}

pub(super) struct Report {
    pub(super) summary: ReportSummary,
    pub(super) artifact: Option<Bytes>,
    pub(super) token: Option<PrinterOutputToken>,
}

impl Report {
    pub(super) async fn prepare(
        job: PrinterJob,
        rendering: Arc<Semaphore>,
        auto_pdf_target: Option<(PathBuf, String)>,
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
        let (format, pages, truncated, artifact, auto_pdf) = match job.decoded.content {
            PrinterContent::Scs {
                pages,
                truncated_tail,
                ..
            } => {
                let count = pages.len();
                let pdf_pages = if is_eoj && auto_pdf_target.is_some() {
                    Some(pages.clone())
                } else {
                    None
                };
                let html_fut = async {
                    match rendering.try_acquire_owned() {
                        Ok(permit) => {
                            let render = tokio::task::spawn_blocking(move || {
                                // A delayed renderer still owns its CPU slot after the report times out.
                                let _permit = permit;
                                render_spool_html_with_limits(
                                    &pages,
                                    &SpoolHtmlMeta::default(),
                                    &SpoolHtmlStyle::default(),
                                    SCS_LIMITS,
                                )
                                .ok()
                                .map(|html| Bytes::from(html.into_bytes().into_boxed_slice()))
                            });
                            time::timeout(Duration::from_secs(2), render)
                                .await
                                .ok()
                                .and_then(Result::ok)
                                .flatten()
                        }
                        Err(_) => None,
                    }
                };
                // Run auto-PDF in its own spawn_blocking isolated from the HTML semaphore/2s timeout.
                let pdf_fut = async {
                    let (Some((dir, session_id)), Some(pdf_pages)) = (auto_pdf_target, pdf_pages)
                    else {
                        return None;
                    };
                    let result = tokio::task::spawn_blocking(move || {
                        let bytes = render_scs_pdf(&pdf_pages)?;
                        write_auto_pdf(&dir, &session_id, job_id, &bytes, &cancelled)
                    })
                    .await;
                    Some(match result {
                        Ok(Ok(filename)) => AutoPdfOutcome {
                            status: "written",
                            filename: Some(filename),
                        },
                        _ => AutoPdfOutcome {
                            status: "failed",
                            filename: None,
                        },
                    })
                };
                let (artifact, auto_pdf) = tokio::join!(html_fut, pdf_fut);
                (Format::Scs, Some(count), truncated_tail, artifact, auto_pdf)
            }
            PrinterContent::HostTransformed { bytes } => (
                Format::HostTransformed,
                None,
                false,
                Some(Bytes::from(bytes.into_boxed_slice())),
                None,
            ),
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
            },
            artifact,
            token,
        }
    }

    pub(super) fn bytes(&self) -> usize {
        self.artifact.as_ref().map_or(0, Bytes::len)
    }
}
