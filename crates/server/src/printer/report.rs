//! Keep rendered artifacts bounded so the registry can evict a whole report at once.
use crate::settings::SCS_LIMITS;
use axum::body::Bytes;
use serde::Serialize;
use std::sync::Arc;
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
pub(super) struct ReportSummary {
    pub(super) id: u64,
    pub(super) format: Format,
    pages: Option<usize>,
    boundary: &'static str,
    truncated: bool,
    pub(super) available: bool,
    pub(super) judgment: &'static str,
}

pub(super) struct Report {
    pub(super) summary: ReportSummary,
    pub(super) artifact: Option<Bytes>,
    pub(super) token: Option<PrinterOutputToken>,
}

impl Report {
    pub(super) async fn prepare(job: PrinterJob, rendering: Arc<Semaphore>) -> Self {
        let (judgment, token) = match job.reply {
            PrinterJobReply::Flushed => ("flushed", None),
            PrinterJobReply::Awaiting(token) => ("awaiting", Some(token)),
        };
        let boundary = match job.decoded.end {
            PrinterJobEnd::EndOfJob => "eoj",
            PrinterJobEnd::Cleared => "clear",
        };
        let (format, pages, truncated, artifact) = match job.decoded.content {
            PrinterContent::Scs {
                pages,
                truncated_tail,
                ..
            } => {
                let count = pages.len();
                let artifact = match rendering.try_acquire_owned() {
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
                };
                (Format::Scs, Some(count), truncated_tail, artifact)
            }
            PrinterContent::HostTransformed { bytes } => (
                Format::HostTransformed,
                None,
                false,
                Some(Bytes::from(bytes.into_boxed_slice())),
            ),
        };
        Self {
            summary: ReportSummary {
                id: job.id.get(),
                format,
                pages,
                boundary,
                truncated,
                available: artifact.is_some(),
                judgment,
            },
            artifact,
            token,
        }
    }

    pub(super) fn bytes(&self) -> usize {
        self.artifact.as_ref().map_or(0, Bytes::len)
    }
}
