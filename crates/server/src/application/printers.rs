//! Saved printer endpoints use the same origin, settings, and grant proofs as display.
use super::{
    Api, ApiError, EFFECT_WAIT, RETIRE_WAIT, access::Access, decode_with_limit, json, settings,
};
use crate::{authority::Principal, printer, settings::Identifier};
use axum::{
    Extension, Router,
    extract::{Path, Request, State, rejection::PathRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use std::sync::Arc;
use tokio::sync::oneshot;

const MAX_BODY: usize = 4096;

impl From<printer::Error> for ApiError {
    fn from(error: printer::Error) -> Self {
        match error {
            printer::Error::Access(error) => error.into(),
            printer::Error::Missing => Self::Missing,
            printer::Error::Busy => Self::Conflict,
            printer::Error::Unavailable => Self::Unavailable,
        }
    }
}

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/printers", get(list).post(start))
        .route("/printers/{handle}", get(snapshot).delete(disconnect))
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
    let (label, plan) = settings::resolve_printer(&api, &actor, selection, session).await?;
    let entry = api
        .printers
        .start(api.authority.clone(), actor.clone(), label, plan)?;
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
    if handle.len() != 32
        || !handle
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(ApiError::Missing);
    }
    Ok((
        actor.clone(),
        api.printers.find(&api.authority, &actor, &handle)?,
    ))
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
    Ok(api.publish_for(&actor, &[proof], reply))
}
