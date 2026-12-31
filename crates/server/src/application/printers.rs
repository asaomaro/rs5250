//! Saved printer endpoints use the same origin, settings, and grant proofs as display.
use super::{
    Api, ApiError, EFFECT_WAIT, RETIRE_WAIT, access::Access, decode_with_limit, json, leased_bytes,
    settings,
};
use crate::{authority::Principal, printer, settings::Identifier};
use axum::{
    Extension, Router,
    body::{Body, Bytes},
    extract::{
        Path, Query, Request, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, oneshot};

const MAX_BODY: usize = 4096;
const PREVIEW_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'self' vscode-webview: vscode-file: https://*.vscode-cdn.net http://127.0.0.1:* http://localhost:*; base-uri 'none'; form-action 'none'; sandbox allow-same-origin allow-modals";
const FILE_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; sandbox";

impl From<printer::Error> for ApiError {
    fn from(error: printer::Error) -> Self {
        match error {
            printer::Error::Access(error) => error.into(),
            printer::Error::Missing => Self::Missing,
            printer::Error::Busy => Self::PrinterBusy,
            printer::Error::Stale => Self::StaleJob,
            printer::Error::Unavailable => Self::Unavailable,
        }
    }
}

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/printers", get(list).post(start))
        .route("/printers/{handle}", get(snapshot).delete(disconnect))
        .route("/printers/{handle}/jobs/{job}/preview", get(preview))
        .route("/printers/{handle}/jobs/{job}/file", get(file))
        .route("/printers/{handle}/jobs/{job}/pdf", get(pdf_file))
        .route("/printers/{handle}/jobs/{job}/decision", post(decide))
        .with_state(api)
}

async fn list(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
) -> Result<Response, ApiError> {
    let actor = access.require()?;
    Ok(api.printers.list(&api.authority, &actor, |rows, grants| {
        api.publish_for(&actor, grants, json(StatusCode::OK, rows))
    })?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    session: Identifier,
    #[serde(default, deserialize_with = "crate::settings::deserialize_object")]
    selection: settings::Selection,
}

async fn start(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Result<Response, ApiError> {
    let actor = access.require()?;
    let Saved { session, selection } = decode_with_limit(request, MAX_BODY).await?;
    let prepared = settings::resolve_printer(&api, &actor, selection, session).await?;
    let entry = api
        .printers
        .start(api.authority.clone(), actor.clone(), prepared)?;
    if let Ok(actor_id) = api.authority.actor(&actor) {
        api.audit.record(
            &actor_id,
            "printer.open",
            Some(entry.handle().to_owned()),
            "ok",
        );
    }
    let reply = json(
        StatusCode::ACCEPTED,
        serde_json::json!({
            "handle": entry.handle(),
            "state": "connecting",
        }),
    );
    Ok(entry.publish_start(|| api.publish_for(&actor, &[entry.creator()], reply))?)
}

type Handle = Result<Path<String>, PathRejection>;

fn find(
    api: &Api,
    access: Access,
    handle: Handle,
) -> Result<(Principal, Arc<printer::Entry>), ApiError> {
    let actor = access.require()?;
    let Path(handle) = handle.map_err(|_| ApiError::Missing)?;
    let entry = find_entry(api, &actor, &handle)?;
    Ok((actor, entry))
}

fn find_entry(api: &Api, actor: &Principal, handle: &str) -> Result<Arc<printer::Entry>, ApiError> {
    if handle.len() != 32
        || !handle
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(ApiError::Missing);
    }
    Ok(api.printers.find(&api.authority, actor, handle)?)
}

type Job = Result<Path<(String, u64)>, PathRejection>;

fn find_job(
    api: &Api,
    access: Access,
    job: Job,
) -> Result<(Principal, Arc<printer::Entry>, u64), ApiError> {
    let actor = access.require()?;
    let Path((handle, job)) = job.map_err(|_| ApiError::Missing)?;
    let entry = find_entry(api, &actor, &handle)?;
    Ok((actor, entry, job))
}

async fn preview(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    job: Job,
) -> Result<Response, ApiError> {
    report(&api, access, job, true)
}

async fn file(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    job: Job,
) -> Result<Response, ApiError> {
    report(&api, access, job, false)
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct PdfQuery {
    page_size: Option<String>,
    font_size: Option<f32>,
}

fn pdf_response(bytes: Bytes, permit: OwnedSemaphorePermit, job_id: u64) -> Response {
    let mut reply = Response::new(Body::from(leased_bytes(bytes, permit)));
    let headers = reply.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"job-{job_id}.pdf\""))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
    headers.insert(header::CONTENT_DISPOSITION, disposition);
    reply
}

async fn pdf_file(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    job: Job,
    query: Result<Query<PdfQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::BadRequest)?;
    let (actor, entry, job_id) = find_job(&api, access, job)?;
    let permit = api.printers.reserve_body()?;
    if query.page_size.is_none() && query.font_size.is_none() {
        return Ok(entry.publish_pdf(job_id, |bytes| {
            let reply = pdf_response(bytes, permit, job_id);
            Ok(api.publish_for(&actor, &[entry.creator()], reply))
        })?);
    }
    let pages = entry.pdf_pages(job_id)?;
    let saved = entry.pdf_options();
    let options = printer::pdf::PdfOptions {
        page_size: query.page_size.or_else(|| saved.page_size.clone()),
        font_size: query.font_size.or(saved.font_size),
    };
    let rendered = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        tokio::task::spawn_blocking(move || {
            printer::pdf::render_scs_pdf_with_options(&pages, &options)
        }),
    )
    .await
    .map_err(|_| ApiError::Unavailable)?
    .map_err(|_| ApiError::Unavailable)?
    .map_err(|_| ApiError::Unavailable)?;
    let bytes = Bytes::from(rendered.into_boxed_slice());
    let reply = pdf_response(bytes, permit, job_id);
    Ok(entry.publish_available_job(job_id, || api.publish_for(&actor, &[entry.creator()], reply))?)
}

fn report(api: &Api, access: Access, job: Job, preview: bool) -> Result<Response, ApiError> {
    let (actor, entry, job) = find_job(api, access, job)?;
    let permit = api.printers.reserve_body()?;
    Ok(entry.publish_report(job, |format, bytes| {
        let reply = document(format, bytes, permit, job, preview)?;
        Ok(api.publish_for(&actor, &[entry.creator()], reply))
    })?)
}

fn document(
    format: printer::Format,
    bytes: Bytes,
    permit: OwnedSemaphorePermit,
    job: u64,
    preview: bool,
) -> Result<Response, printer::Error> {
    let (media, extension) = match format {
        printer::Format::Scs => ("text/html; charset=utf-8", "html"),
        printer::Format::HostTransformed if !preview => ("application/octet-stream", "prn"),
        printer::Format::HostTransformed => return Err(printer::Error::Missing),
    };
    let mut reply = Response::new(Body::from(leased_bytes(bytes, permit)));
    let headers = reply.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(media));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(if preview { PREVIEW_POLICY } else { FILE_POLICY }),
    );
    let disposition = if preview {
        HeaderValue::from_static("inline")
    } else {
        HeaderValue::from_str(&format!(
            "attachment; filename=\"rs5250-report-{job}.{extension}\""
        ))
        .map_err(|_| printer::Error::Unavailable)?
    };
    headers.insert(header::CONTENT_DISPOSITION, disposition);
    Ok(reply)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    decision: printer::Choice,
}

async fn decide(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    job: Job,
    request: Request,
) -> Result<Response, ApiError> {
    let (actor, entry, job) = find_job(&api, access, job)?;
    let Decision { decision } = decode_with_limit(request, MAX_BODY).await?;
    let pending = entry.enqueue(&api.authority, actor.clone(), job, decision)?;
    let receipt = pending.await.map_err(|_| ApiError::Unavailable)?;
    if let Ok(actor_id) = api.authority.actor(&actor) {
        let action = match decision {
            printer::Choice::Written => "printer.job.confirm",
            printer::Choice::Cancel => "printer.job.cancel",
        };
        let outcome = if receipt.accepted() { "ok" } else { "error" };
        api.audit.record(
            &actor_id,
            action,
            Some(format!("{}:{job}", entry.handle())),
            outcome,
        );
    }
    Ok(entry.publish_receipt(|| {
        api.publish_for(&actor, &[entry.creator()], json(StatusCode::OK, receipt))
    })?)
}

async fn snapshot(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
) -> Result<Response, ApiError> {
    let (actor, entry) = find(&api, access, handle)?;
    Ok(entry.snapshot(|summary| {
        let reply = api.publish_for(&actor, &[entry.creator()], json(StatusCode::OK, summary));
        let published = reply.status() == StatusCode::OK;
        (reply, published)
    })?)
}

async fn disconnect(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
) -> Result<Response, ApiError> {
    let (actor, entry) = find(&api, access, handle)?;
    let handle_id = entry.handle().to_owned();
    let permit = entry.disconnect(&api.authority, &actor)?;
    let proof = entry.creator();
    let (done, closed) = oneshot::channel();
    tokio::spawn(async move {
        entry.wait_closed().await;
        drop(permit);
        let _ = done.send(());
    });
    let reply = match tokio::time::timeout(EFFECT_WAIT + RETIRE_WAIT, closed).await {
        Ok(Ok(())) => json(StatusCode::OK, serde_json::json!({"state":"closed"})),
        _ => ApiError::Unavailable.into_response(),
    };
    if let Ok(actor_id) = api.authority.actor(&actor) {
        let outcome = if reply.status().is_success() {
            "ok"
        } else {
            "error"
        };
        api.audit
            .record(&actor_id, "printer.close", Some(handle_id), outcome);
    }
    Ok(api.publish_for(&actor, &[proof], reply))
}

pub(super) async fn call_list(api: Api, principal: Principal) -> Response {
    list(State(api), Extension(Access::from_principal(principal)))
        .await
        .unwrap_or_else(IntoResponse::into_response)
}

pub(super) async fn call_start(api: Api, principal: Principal, request: Request) -> Response {
    start(
        State(api),
        Extension(Access::from_principal(principal)),
        request,
    )
    .await
    .unwrap_or_else(IntoResponse::into_response)
}

pub(super) async fn call_snapshot(api: Api, principal: Principal, handle: String) -> Response {
    snapshot(
        State(api),
        Extension(Access::from_principal(principal)),
        Ok(Path(handle)),
    )
    .await
    .unwrap_or_else(IntoResponse::into_response)
}

pub(super) async fn call_disconnect(api: Api, principal: Principal, handle: String) -> Response {
    disconnect(
        State(api),
        Extension(Access::from_principal(principal)),
        Ok(Path(handle)),
    )
    .await
    .unwrap_or_else(IntoResponse::into_response)
}

pub(super) async fn call_disconnect_admin(
    api: Api,
    principal: Principal,
    handle: String,
) -> Response {
    if handle.len() != 32
        || !handle
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return ApiError::Missing.into_response();
    }
    let (entry, permit) = match api
        .printers
        .disconnect_admin(&api.authority, &principal, &handle)
    {
        Ok(pair) => pair,
        Err(error) => return ApiError::from(error).into_response(),
    };
    let handle_id = entry.handle().to_owned();
    let proof = entry.creator();
    let (done, closed) = oneshot::channel();
    tokio::spawn(async move {
        entry.wait_closed().await;
        drop(permit);
        let _ = done.send(());
    });
    let reply = match tokio::time::timeout(EFFECT_WAIT + RETIRE_WAIT, closed).await {
        Ok(Ok(())) => json(StatusCode::OK, serde_json::json!({"state":"closed"})),
        _ => ApiError::Unavailable.into_response(),
    };
    if let Ok(actor_id) = api.authority.actor(&principal) {
        let outcome = if reply.status().is_success() {
            "ok"
        } else {
            "error"
        };
        api.audit
            .record(&actor_id, "printer.close", Some(handle_id), outcome);
    }
    api.publish_for(&principal, &[proof], reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn report_body_reservations_survive_response_destruction_and_frame_clones() {
        let registry = printer::Registry::default();
        let mut frames = Vec::new();
        for job in 1..=8 {
            let document = document(
                printer::Format::HostTransformed,
                Bytes::from_static(b"fixture"),
                registry.reserve_body().unwrap(),
                job,
                false,
            )
            .unwrap();
            frames.push(
                axum::body::to_bytes(document.into_body(), 16)
                    .await
                    .unwrap(),
            );
        }
        let frame = frames.pop().unwrap();
        let shared = frame.clone();
        drop(frame);
        assert!(matches!(registry.reserve_body(), Err(printer::Error::Busy)));
        drop(shared);
        assert!(registry.reserve_body().is_ok());
    }
}
