use super::{
    Api, ApiError, EFFECT_WAIT, RETIRE_WAIT, access::Access, decode_with_limit, json, settings,
};
use crate::{
    authority::Principal,
    settings::Identifier,
    terminal::{self, Connected, InputCommand, RegisteredTerminal, RegistryError},
};
use axum::{
    Extension, Router,
    extract::{Path, Request, State, rejection::PathRejection},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use std::sync::Arc;
use tokio::sync::oneshot;

const MAX_INPUT_BODY: usize = 4096;

impl IntoResponse for RegistryError {
    fn into_response(self) -> Response {
        match self {
            Self::Access(error) => ApiError::from(error).into_response(),
            Self::Terminal(error) => error.into_response(),
        }
    }
}

pub(super) fn routes(api: Api) -> Router {
    Router::new()
        .route("/terminals", get(list).post(start))
        .route("/terminals/{handle}", get(snapshot).delete(disconnect))
        .route("/terminals/{handle}/input", post(input))
        .with_state(api)
}

async fn list(State(api): State<Api>, Extension(access): Extension<Access>) -> Response {
    let actor = match access.require() {
        Ok(actor) => actor,
        Err(error) => return error.into_response(),
    };
    match api.terminals.list(&api.authority, &actor) {
        Ok((entries, grants)) => api.publish_for(&actor, &grants, json(StatusCode::OK, entries)),
        Err(error) => error.into_response(),
    }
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
    let Saved { session, selection } = decode_with_limit(request, MAX_INPUT_BODY).await?;
    let (label, transport, options) =
        settings::resolve_display(&api, &actor, selection, session).await?;
    let entry = match api.terminals.start(
        api.authority.clone(),
        actor.clone(),
        label,
        transport,
        options,
    ) {
        Ok(entry) => entry,
        Err(error) => return Ok(error.into_response()),
    };
    let reply = json(
        StatusCode::ACCEPTED,
        Connected {
            handle: entry.handle().into(),
        },
    );
    Ok(api.publish_for(&actor, &[entry.creator()], reply))
}

type Handle = Result<Path<String>, PathRejection>;

fn find(
    api: &Api,
    access: Access,
    handle: Handle,
) -> Result<(Principal, Arc<RegisteredTerminal>), RegistryError> {
    let actor = access
        .require()
        .map_err(|_| crate::authority::Error::InvalidCredential)?;
    let Path(handle) = handle.map_err(|_| terminal::Error::Missing)?;
    if handle.len() != 32
        || !handle
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(terminal::Error::Missing.into());
    }
    let entry = api.terminals.find(&api.authority, &actor, &handle)?;
    Ok((actor, entry))
}

async fn snapshot(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
    headers: HeaderMap,
) -> Response {
    let (actor, entry) = match find(&api, access, handle) {
        Ok(found) => found,
        Err(error) => return error.into_response(),
    };
    if let Err(error) = entry.claim(&api.authority, &actor) {
        return error.into_response();
    }
    let reply = entry
        .publication(None)
        .and_then(|publication| {
            terminal::snapshot_response(publication.ok_or(terminal::Error::Missing)?, &headers)
        })
        .unwrap_or_else(IntoResponse::into_response);
    api.publish_for(&actor, &[entry.creator()], reply)
}

async fn input(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
    request: Request,
) -> Response {
    let (actor, entry) = match find(&api, access, handle) {
        Ok(found) => found,
        Err(error) => return error.into_response(),
    };
    let command: InputCommand = match decode_with_limit(request, MAX_INPUT_BODY).await {
        Ok(command) => command,
        Err(error) => return error.into_response(),
    };
    let Some(actions) = command.action.into_steps() else {
        return terminal::Error::Invalid.into_response();
    };
    let pending = entry.enqueue(&api.authority, actor.clone(), &command.version, actions);
    let reply = match pending {
        Ok(pending) => match pending.await {
            Ok(mutation) => json(StatusCode::OK, mutation),
            Err(_) => terminal::Error::Unavailable.into_response(),
        },
        Err(error) => error.into_response(),
    };
    api.publish_for(&actor, &[entry.creator()], reply)
}

async fn disconnect(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
) -> Response {
    let (actor, entry) = match find(&api, access, handle) {
        Ok(found) => found,
        Err(error) => return error.into_response(),
    };
    let permit = match entry.disconnect(&api.authority, &actor) {
        Ok(permit) => permit,
        Err(error) => return error.into_response(),
    };
    let proof = entry.creator();
    let (closed, closing) = oneshot::channel();
    let registry = api.terminals.clone();
    tokio::spawn(async move {
        entry.wait_closed().await;
        registry.forget_closed(&entry);
        drop(permit);
        let _ = closed.send(());
    });
    let reply = match tokio::time::timeout(EFFECT_WAIT + RETIRE_WAIT, closing).await {
        Ok(Ok(())) => terminal::closed_response(),
        _ => terminal::Error::Unavailable.into_response(),
    };
    api.publish_for(&actor, &[proof], reply)
}
