use super::{
    Api, ApiError, EFFECT_WAIT, RETIRE_WAIT, access::Access, decode_with_limit, json, leased_bytes,
    macros, settings,
};
use crate::{
    authority::Principal,
    settings::Identifier,
    terminal::{
        self, AssociationView, Connected, DisplayProtocol, DraftField, InputCommand,
        RegisteredTerminal, RegistryError, SavedAction, Tn3270Action, VtAction, commit_draft_steps,
        secret_draft_field,
    },
};
use axum::{
    Extension, Router,
    body::{Body, to_bytes},
    extract::{
        Path, Query, Request, State,
        rejection::{PathRejection, QueryRejection},
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{delete, get, post},
};
use futures_core::Stream;
use serde::Deserialize;
use std::{
    convert::Infallible,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};
use tokio::sync::{OwnedSemaphorePermit, mpsc, oneshot};

const MAX_INPUT_BODY: usize = 32768;
// A full alternate-screen draft is one bounded intent, never a sequence of input HTTP requests.
const MAX_DRAFT_BODY: usize = 256 * 1024;
const MAX_SAVED_REPLY: usize = 8 * 1024 * 1024;
const MAX_SNAPSHOT_WAIT_MS: u64 = 25_000;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SnapshotQuery {
    wait_ms: Option<u64>,
}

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
        .route("/terminals/{handle}/events", get(events))
        .route("/terminals/{handle}/ws", get(ws_upgrade))
        .route("/terminals/{handle}/printer", get(associated_printer))
        .route("/terminals/{handle}/input", post(input))
        .route("/terminals/{handle}/macro-step", post(macro_step))
        .route("/terminals/{handle}/reserve", delete(release_reservation))
        .with_state(api)
}

pub(super) async fn call_list(api: Api, principal: Principal) -> Response {
    list(State(api), Extension(Access::from_principal(principal))).await
}

pub(crate) async fn call_start(api: Api, principal: Principal, request: Request) -> Response {
    start(
        State(api),
        Extension(Access::from_principal(principal)),
        request,
    )
    .await
    .unwrap_or_else(IntoResponse::into_response)
}

pub(crate) async fn call_snapshot(api: Api, principal: Principal, handle: String) -> Response {
    snapshot(
        State(api),
        Extension(Access::from_principal(principal)),
        Ok(Path(handle)),
        Ok(Query(SnapshotQuery::default())),
        HeaderMap::new(),
    )
    .await
}

pub(crate) async fn call_input(
    api: Api,
    principal: Principal,
    handle: String,
    request: Request,
) -> Response {
    input(
        State(api),
        Extension(Access::from_principal(principal)),
        Ok(Path(handle)),
        request,
    )
    .await
}

pub(crate) async fn call_disconnect(api: Api, principal: Principal, handle: String) -> Response {
    disconnect(
        State(api),
        Extension(Access::from_principal(principal)),
        Ok(Path(handle)),
    )
    .await
}

async fn list(State(api): State<Api>, Extension(access): Extension<Access>) -> Response {
    let actor = match access.require() {
        Ok(actor) => actor,
        Err(error) => return error.into_response(),
    };
    let permit = match api.terminals.reserve_http() {
        Ok(permit) => permit,
        Err(error) => return error.into_response(),
    };
    let listed = match api.terminals.list(&api.authority, &actor) {
        Ok(listed) => listed,
        Err(error) => return error.into_response(),
    };
    let grants: Vec<_> = listed.entries.iter().map(|entry| entry.creator()).collect();
    let reply = hold_body(json(StatusCode::OK, listed.rows), permit).await;
    api.terminals
        .publish_list(&listed.entries, || api.publish_for(&actor, &grants, reply))
        .unwrap_or_else(|error| api.publish_for(&actor, &grants, error.into_response()))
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
    let (label, plan) = settings::resolve_display(&api, &actor, selection, session).await?;
    let entry = match api
        .terminals
        .start(api.authority.clone(), actor.clone(), label, plan)
    {
        Ok(entry) => {
            if let Ok(audit_actor) = api.authority.actor(&actor) {
                api.audit.record(
                    &audit_actor,
                    "terminal.open",
                    Some(entry.handle().to_owned()),
                    "ok",
                );
            }
            entry
        }
        Err(error) => {
            if let Ok(audit_actor) = api.authority.actor(&actor) {
                api.audit.record(&audit_actor, "terminal.open", None, "error");
            }
            return Ok(error.into_response());
        }
    };
    let reply = json(
        StatusCode::ACCEPTED,
        Connected {
            handle: entry.handle().into(),
        },
    );
    Ok(publish_entry(&api, &actor, &entry, reply))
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

async fn associated_printer(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
) -> Result<Response, RegistryError> {
    let (actor, display) = find(&api, access, handle)?;
    if actor.grant() != display.creator() {
        return Err(crate::authority::Error::Forbidden.into());
    }
    Ok(display.publish_association(|view| {
        let (status, reason) = match view {
            AssociationView::None => ("none", None),
            AssociationView::Device => ("device", None),
            AssociationView::Connecting => ("connecting", None),
            AssociationView::Unavailable(issue) => ("unavailable", issue.map(|item| item.as_str())),
            AssociationView::Linked(printer) => {
                if let Some(reply) = printer.publish_associated(|handle, label| {
                    let reply = api.publish_for(
                        &actor,
                        &[display.creator(), printer.creator()],
                        json(
                            StatusCode::OK,
                            serde_json::json!({"state":"ready", "handle":handle, "label":label}),
                        ),
                    );
                    let published = reply.status() == StatusCode::OK;
                    (reply, published)
                }) {
                    return reply;
                }
                ("unavailable", None)
            }
        };
        let body = match reason {
            Some(reason) => serde_json::json!({"state":status, "reason":reason}),
            None => serde_json::json!({"state":status}),
        };
        api.publish_for(&actor, &[display.creator()], json(StatusCode::OK, body))
    })?)
}

async fn snapshot(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
    query: Result<Query<SnapshotQuery>, QueryRejection>,
    headers: HeaderMap,
) -> Response {
    let Query(query) = match query {
        Ok(query) => query,
        Err(_) => return terminal::Error::Invalid.into_response(),
    };
    let (actor, entry) = match find(&api, access, handle) {
        Ok(found) => found,
        Err(error) => return error.into_response(),
    };
    if let Err(error) = entry.claim(&api.authority, &actor) {
        return error.into_response();
    }
    if let Some(wait_ms) = query.wait_ms.filter(|&ms| ms > 0)
        && let Some(etag) = terminal::one_header(&headers, "if-none-match")
    {
        entry
            .wait_for_change(etag, Duration::from_millis(wait_ms.min(MAX_SNAPSHOT_WAIT_MS)))
            .await;
    }
    let permit = match api.terminals.reserve_http() {
        Ok(permit) => permit,
        Err(error) => return error.into_response(),
    };
    let reply = entry
        .publication()
        .and_then(|publication| {
            terminal::snapshot_response(publication.ok_or(terminal::Error::Missing)?, &headers)
        })
        .unwrap_or_else(IntoResponse::into_response);
    let reply = hold_body(reply, permit).await;
    publish_entry(&api, &actor, &entry, reply)
}

struct SseStream(mpsc::Receiver<Result<Event, Infallible>>);

impl Stream for SseStream {
    type Item = Result<Event, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

/// Streams versioned terminal snapshots over SSE immediately as host records arrive,
/// avoiding per-frame HTTP reconnect latency (e.g. multi-record WINDOW border screens).
async fn events(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
) -> Response {
    let (actor, entry) = match find(&api, access, handle) {
        Ok(found) => found,
        Err(error) => return error.into_response(),
    };
    if let Err(error) = entry.claim(&api.authority, &actor) {
        return error.into_response();
    }
    let (tx, rx) = mpsc::channel::<Result<Event, Infallible>>(16);
    let authority = api.authority.clone();
    tokio::spawn(async move {
        let mut updates = entry.subscribe_updates();
        let _ = updates.borrow_and_update();
        let mut last_tag: Option<String> = None;
        loop {
            if authority.admit(&actor, Some(entry.creator())).is_err() {
                break;
            }
            match entry.publication() {
                Ok(Some(publication)) => {
                    let terminal_state = publication.is_terminal();
                    let tag = publication.tag();
                    if last_tag.as_deref() != Some(tag.as_str()) {
                        match publication.into_snapshot_json() {
                            Ok((etag, body)) => {
                                last_tag = Some(etag.clone());
                                let event = Event::default().event("snapshot").id(etag).data(body);
                                if tx.send(Ok(event)).await.is_err() {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    if terminal_state {
                        break;
                    }
                }
                _ => break,
            }
            if updates.changed().await.is_err() {
                break;
            }
        }
    });
    let mut response = Sse::new(SseStream(rx))
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("keep-alive"),
        )
        .into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response.headers_mut().insert(
        header::HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    response
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WsClientMessage {
    Input {
        id: u64,
        version: String,
        action: serde_json::Value,
    },
    MacroStep {
        id: u64,
        version: String,
        aid: String,
        cursor: u16,
        #[serde(default)]
        fields: Vec<MacroStepField>,
    },
    Pong,
}

fn ws_error_reply(id: u64, status: StatusCode, code: &str) -> String {
    serde_json::json!({
        "type": "input_reply",
        "id": id,
        "ok": false,
        "status": status.as_u16(),
        "code": code,
    })
    .to_string()
}

fn ws_registry_error(id: u64, error: RegistryError) -> String {
    match error {
        RegistryError::Access(access) => {
            let api_err = ApiError::from(access);
            let status = match api_err {
                ApiError::Unauthorized => StatusCode::UNAUTHORIZED,
                ApiError::Forbidden => StatusCode::FORBIDDEN,
                _ => StatusCode::BAD_REQUEST,
            };
            ws_error_reply(id, status, "ACCESS_DENIED")
        }
        RegistryError::Terminal(err) => {
            let (status, code) = match err {
                terminal::Error::Invalid => (StatusCode::BAD_REQUEST, "INVALID_INPUT"),
                terminal::Error::Missing => (StatusCode::NOT_FOUND, "NOT_FOUND"),
                terminal::Error::Stale => (StatusCode::CONFLICT, "STALE_DISPLAY"),
                terminal::Error::Busy => (StatusCode::CONFLICT, "BUSY"),
                terminal::Error::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "UNAVAILABLE"),
            };
            ws_error_reply(id, status, code)
        }
    }
}

fn decode_ws_input(
    protocol: DisplayProtocol,
    version: String,
    action: serde_json::Value,
) -> Option<(String, SavedAction)> {
    let raw = serde_json::json!({ "version": version, "action": action });
    match protocol {
        DisplayProtocol::Tn5250 => {
            let command: InputCommand = serde_json::from_value(raw).ok()?;
            Some((
                command.version,
                SavedAction::Tn5250(command.action.into_steps()?),
            ))
        }
        DisplayProtocol::Tn3270 => {
            let command: InputCommand<Tn3270Action> = serde_json::from_value(raw).ok()?;
            Some((command.version, command.action.validated()?))
        }
        DisplayProtocol::Vt => {
            let command: InputCommand<VtAction> = serde_json::from_value(raw).ok()?;
            Some((command.version, command.action.validated()?))
        }
    }
}

/// Upgrades an authenticated terminal session to a bidirectional WebSocket for 0ms
/// screen push and low-latency input/macro-step submission on a single connection.
async fn ws_upgrade(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
    ws: WebSocketUpgrade,
) -> Response {
    let (actor, entry) = match find(&api, access, handle) {
        Ok(found) => found,
        Err(error) => return error.into_response(),
    };
    if let Err(error) = entry.claim(&api.authority, &actor) {
        return error.into_response();
    }
    ws.max_message_size(MAX_DRAFT_BODY)
        .max_frame_size(MAX_DRAFT_BODY)
        .on_upgrade(move |socket| handle_terminal_ws(api, actor, entry, socket))
}

async fn send_ws_snapshot(
    socket: &mut WebSocket,
    entry: &RegisteredTerminal,
    last_tag: &mut Option<String>,
) -> Option<bool> {
    let publication = entry.publication().ok()??;
    let is_terminal = publication.is_terminal();
    let tag = publication.tag();
    if last_tag.as_deref() != Some(tag.as_str()) {
        let (etag, body) = publication.into_snapshot_json().ok()?;
        *last_tag = Some(etag.clone());
        let frame = format!(
            "{{\"type\":\"snapshot\",\"etag\":{},\"snapshot\":{}}}",
            serde_json::to_string(&etag).ok()?,
            body
        );
        socket.send(Message::Text(frame.into())).await.ok()?;
    }
    Some(is_terminal)
}

async fn handle_terminal_ws(
    api: Api,
    actor: Principal,
    entry: Arc<RegisteredTerminal>,
    mut socket: WebSocket,
) {
    let mut updates = entry.subscribe_updates();
    let _ = updates.borrow_and_update();
    let mut last_tag: Option<String> = None;
    let (reply_tx, mut reply_rx) = mpsc::channel::<String>(32);
    let mut heartbeat = tokio::time::interval(Duration::from_secs(25));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    heartbeat.tick().await;

    match send_ws_snapshot(&mut socket, &entry, &mut last_tag).await {
        Some(true) | None => {
            let _ = socket.send(Message::Close(None)).await;
            return;
        }
        Some(false) => {}
    }

    loop {
        tokio::select! {
            biased;
            changed = updates.changed() => {
                if changed.is_err() || api.authority.admit(&actor, Some(entry.creator())).is_err() {
                    break;
                }
                match send_ws_snapshot(&mut socket, &entry, &mut last_tag).await {
                    Some(true) | None => break,
                    Some(false) => {}
                }
            }
            Some(reply) = reply_rx.recv() => {
                if socket.send(Message::Text(reply.into())).await.is_err() {
                    break;
                }
            }
            _ = heartbeat.tick() => {
                if api.authority.admit(&actor, Some(entry.creator())).is_err() {
                    break;
                }
                if socket.send(Message::Text("{\"type\":\"ping\"}".into())).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if api.authority.admit(&actor, Some(entry.creator())).is_err() {
                            break;
                        }
                        let Ok(message) = serde_json::from_str::<WsClientMessage>(&text) else {
                            continue;
                        };
                        match message {
                            WsClientMessage::Pong => {}
                            WsClientMessage::Input { id, version, action } => {
                                let Some((version, action)) = decode_ws_input(entry.protocol(), version, action) else {
                                    let _ = reply_tx.try_send(ws_error_reply(id, StatusCode::BAD_REQUEST, "INVALID_INPUT"));
                                    continue;
                                };
                                match entry.enqueue(&api.authority, actor.clone(), &version, action) {
                                    Ok(pending) => {
                                        let tx = reply_tx.clone();
                                        tokio::spawn(async move {
                                            let payload = match pending.await {
                                                Ok(mutation) => serde_json::json!({
                                                    "type": "input_reply",
                                                    "id": id,
                                                    "ok": true,
                                                    "reply": mutation,
                                                })
                                                .to_string(),
                                                Err(_) => ws_error_reply(id, StatusCode::SERVICE_UNAVAILABLE, "UNAVAILABLE"),
                                            };
                                            let _ = tx.send(payload).await;
                                        });
                                    }
                                    Err(error) => {
                                        let _ = reply_tx.try_send(ws_registry_error(id, error));
                                    }
                                }
                            }
                            WsClientMessage::MacroStep { id, version, aid, cursor, fields } => {
                                if entry.protocol() != DisplayProtocol::Tn5250 || fields.len() > 128 {
                                    let _ = reply_tx.try_send(ws_error_reply(id, StatusCode::BAD_REQUEST, "INVALID_INPUT"));
                                    continue;
                                }
                                let api = api.clone();
                                let actor = actor.clone();
                                let entry = entry.clone();
                                let tx = reply_tx.clone();
                                tokio::spawn(async move {
                                    let mut drafts = Vec::with_capacity(fields.len());
                                    let mut secret_specs = Vec::new();
                                    let mut secret_requests = Vec::new();
                                    for item in fields {
                                        match item {
                                            MacroStepField::Draft(field) => drafts.push(field),
                                            MacroStepField::Secret(secret) => {
                                                secret_specs.push((secret.start, secret.length));
                                                secret_requests.push((secret.macro_id, secret.step, secret.field));
                                            }
                                        }
                                    }
                                    let secret_values = match macros::resolve_secret_values(&api, &actor, secret_requests).await {
                                        Ok(values) => values,
                                        Err(_) => {
                                            let _ = tx.send(ws_error_reply(id, StatusCode::BAD_REQUEST, "REQUEST_FAILED")).await;
                                            return;
                                        }
                                    };
                                    for ((start, length), value) in secret_specs.into_iter().zip(secret_values.into_iter()) {
                                        let Some(field) = secret_draft_field(start, length, value.as_str()) else {
                                            let _ = tx.send(ws_error_reply(id, StatusCode::BAD_REQUEST, "INVALID_INPUT")).await;
                                            return;
                                        };
                                        drafts.push(field);
                                    }
                                    let Some(action) = commit_draft_steps(drafts, cursor, aid) else {
                                        let _ = tx.send(ws_error_reply(id, StatusCode::BAD_REQUEST, "INVALID_INPUT")).await;
                                        return;
                                    };
                                    let payload = match entry.enqueue(&api.authority, actor, &version, action) {
                                        Ok(pending) => match pending.await {
                                            Ok(mutation) => serde_json::json!({
                                                "type": "input_reply",
                                                "id": id,
                                                "ok": true,
                                                "reply": mutation,
                                            })
                                            .to_string(),
                                            Err(_) => ws_error_reply(id, StatusCode::SERVICE_UNAVAILABLE, "UNAVAILABLE"),
                                        },
                                        Err(error) => ws_registry_error(id, error),
                                    };
                                    let _ = tx.send(payload).await;
                                });
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Pong(_))) => {}
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(Message::Binary(_))) => {}
                }
            }
        }
    }
    let _ = socket.send(Message::Close(None)).await;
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
    let permit = match api.terminals.reserve_http() {
        Ok(permit) => permit,
        Err(error) => return error.into_response(),
    };
    let (version, action) = match decode_input(entry.protocol(), request).await {
        Ok(command) => command,
        Err(error) => return error.into_response(),
    };
    let Some(action) = action else {
        return terminal::Error::Invalid.into_response();
    };
    let pending = entry.enqueue(&api.authority, actor.clone(), &version, action);
    let reply = match pending {
        Ok(pending) => match pending.await {
            Ok(mutation) => json(StatusCode::OK, mutation),
            Err(_) => terminal::Error::Unavailable.into_response(),
        },
        Err(error) => error.into_response(),
    };
    let reply = hold_body(reply, permit).await;
    publish_entry(&api, &actor, &entry, reply)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MacroSecretRef {
    start: u16,
    length: u16,
    macro_id: Identifier,
    step: usize,
    field: u16,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum MacroStepField {
    Draft(DraftField),
    Secret(MacroSecretRef),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MacroStepCommand {
    version: String,
    aid: String,
    cursor: u16,
    #[serde(default)]
    fields: Vec<MacroStepField>,
}

async fn macro_step(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
    request: Request,
) -> Response {
    let (actor, entry) = match find(&api, access, handle) {
        Ok(found) => found,
        Err(error) => return error.into_response(),
    };
    let permit = match api.terminals.reserve_http() {
        Ok(permit) => permit,
        Err(error) => return error.into_response(),
    };
    if entry.protocol() != DisplayProtocol::Tn5250 {
        return terminal::Error::Invalid.into_response();
    }
    let command: MacroStepCommand = match decode_with_limit(request, MAX_DRAFT_BODY).await {
        Ok(command) => command,
        Err(error) => return error.into_response(),
    };
    if command.fields.len() > 128 {
        return terminal::Error::Invalid.into_response();
    }
    let mut drafts = Vec::with_capacity(command.fields.len());
    let mut secret_specs = Vec::new();
    let mut secret_requests = Vec::new();
    for item in command.fields {
        match item {
            MacroStepField::Draft(field) => drafts.push(field),
            MacroStepField::Secret(secret) => {
                secret_specs.push((secret.start, secret.length));
                secret_requests.push((secret.macro_id, secret.step, secret.field));
            }
        }
    }
    let secret_values = match macros::resolve_secret_values(&api, &actor, secret_requests).await {
        Ok(values) => values,
        Err(error) => return error.into_response(),
    };
    for ((start, length), value) in secret_specs.into_iter().zip(secret_values.into_iter()) {
        let Some(field) = secret_draft_field(start, length, value.as_str()) else {
            return terminal::Error::Invalid.into_response();
        };
        drafts.push(field);
    }
    let Some(action) = commit_draft_steps(drafts, command.cursor, command.aid) else {
        return terminal::Error::Invalid.into_response();
    };
    let pending = entry.enqueue(&api.authority, actor.clone(), &command.version, action);
    let reply = match pending {
        Ok(pending) => match pending.await {
            Ok(mutation) => json(StatusCode::OK, mutation),
            Err(_) => terminal::Error::Unavailable.into_response(),
        },
        Err(error) => error.into_response(),
    };
    let reply = hold_body(reply, permit).await;
    publish_entry(&api, &actor, &entry, reply)
}

async fn decode_input(
    protocol: DisplayProtocol,
    request: Request,
) -> Result<(String, Option<SavedAction>), ApiError> {
    Ok(match protocol {
        DisplayProtocol::Tn5250 => {
            let command: InputCommand = decode_with_limit(request, MAX_DRAFT_BODY).await?;
            (
                command.version,
                command.action.into_steps().map(SavedAction::Tn5250),
            )
        }
        DisplayProtocol::Tn3270 => {
            let command: InputCommand<Tn3270Action> =
                decode_with_limit(request, MAX_INPUT_BODY).await?;
            (command.version, command.action.validated())
        }
        DisplayProtocol::Vt => {
            let command: InputCommand<VtAction> =
                decode_with_limit(request, MAX_INPUT_BODY).await?;
            (command.version, command.action.validated())
        }
    })
}

fn publish_entry(
    api: &Api,
    actor: &Principal,
    entry: &RegisteredTerminal,
    reply: Response,
) -> Response {
    entry
        .publish_response(|| api.publish_for(actor, &[entry.creator()], reply))
        .unwrap_or_else(|error| api.publish_for(actor, &[entry.creator()], error.into_response()))
}

async fn hold_body(reply: Response, permit: OwnedSemaphorePermit) -> Response {
    let (parts, body) = reply.into_parts();
    let Ok(bytes) = to_bytes(body, MAX_SAVED_REPLY).await else {
        return terminal::Error::Unavailable.into_response();
    };
    if bytes.is_empty() {
        return Response::from_parts(parts, Body::empty());
    }
    let frame = leased_bytes(bytes, permit);
    Response::from_parts(parts, Body::from(frame))
}

async fn release_reservation(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    handle: Handle,
) -> Response {
    let (actor, entry) = match find(&api, access, handle) {
        Ok(found) => found,
        Err(error) => return error.into_response(),
    };
    let handle_id = entry.handle();
    api.hllapi.force_release_handle(handle_id);
    let _ = api.terminals.set_reserved(handle_id, None);
    if let Ok(audit_actor) = api.authority.actor(&actor) {
        api.audit.record(
            &audit_actor,
            "terminal.reserve.release",
            Some(handle_id.to_owned()),
            "ok",
        );
    }
    let reply = json(StatusCode::OK, serde_json::json!({ "released": true }));
    publish_entry(&api, &actor, &entry, reply)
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
    let handle_id = entry.handle().to_owned();
    api.hllapi.force_release_handle(&handle_id);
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
    if let Ok(audit_actor) = api.authority.actor(&actor) {
        api.audit.record(
            &audit_actor,
            "terminal.close",
            Some(handle_id),
            if reply.status().is_success() {
                "ok"
            } else {
                "error"
            },
        );
    }
    api.publish_for(&actor, &[proof], reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Registry;

    #[tokio::test]
    async fn saved_reply_capacity_follows_frames_until_the_last_clone_is_released() {
        let registry = Registry::default();
        let mut frames = Vec::new();
        for _ in 0..8 {
            let reply = json(StatusCode::OK, serde_json::json!({"state": "open"}));
            let held = hold_body(reply, registry.reserve_http().unwrap()).await;
            frames.push(to_bytes(held.into_body(), MAX_SAVED_REPLY).await.unwrap());
        }
        let data = frames.pop().unwrap();
        let delayed = data.clone();
        drop(data);
        assert!(matches!(
            registry.reserve_http(),
            Err(terminal::Error::Busy)
        ));
        drop(delayed);
        assert!(registry.reserve_http().is_ok());
    }
}
