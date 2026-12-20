//! Authorized MCP HTTP endpoint (`POST /api/mcp`) and shared in-process JSON-RPC dispatcher.
pub(crate) mod protocol;

use super::{
    Api, ApiError,
    access::{self, Access},
    host, json, printers, settings, terminals,
};
use crate::{authority::Principal, terminal::random_handle};
use axum::{
    Extension, Router,
    body::{Body, to_bytes},
    extract::{Request, State},
    http::{HeaderName, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use protocol::{
    CallToolParams, CallToolResult, ERR_INVALID_PARAMS, ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND,
    RpcRequest, RpcResponse, StreamablePayload, initialize_result, parse_request,
    parse_streamable_payload, tool_catalog,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{Mutex, OnceLock},
    time::Duration,
};

const MAX_MCP_BODY: usize = 64 * 1024;
const MAX_MCP_TOOL_REPLY: usize = 8 * 1024 * 1024;
const MAX_MCP_SESSIONS: usize = 256;
const HEADER_MCP_SESSION_ID: HeaderName = HeaderName::from_static("mcp-session-id");

static STREAMABLE_SESSIONS: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();

fn session_store() -> &'static Mutex<VecDeque<String>> {
    STREAMABLE_SESSIONS.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_MCP_SESSIONS)))
}

fn register_session_id(id: &str) {
    if let Ok(mut guard) = session_store().lock() {
        if guard.iter().any(|existing| existing == id) {
            return;
        }
        while guard.len() >= MAX_MCP_SESSIONS {
            guard.pop_front();
        }
        guard.push_back(id.to_owned());
    }
}

fn remove_session_id(id: &str) -> bool {
    if let Ok(mut guard) = session_store().lock()
        && let Some(pos) = guard.iter().position(|existing| existing == id)
    {
        guard.remove(pos);
        return true;
    }
    false
}

const KNOWN_TOOLS: [&str; 45] = [
    "settings_list_configuration",
    "terminal_connect",
    "terminal_list",
    "terminal_snapshot",
    "terminal_input",
    "terminal_disconnect",
    "terminal_send_key",
    "terminal_wait_screen",
    "terminal_set_fields",
    "printer_list",
    "printer_connect",
    "printer_snapshot",
    "printer_disconnect",
    "host_attributes",
    "host_signon_verify",
    "host_command",
    "host_list_objects",
    "host_list_users",
    "host_list_jobs",
    "host_list_spools",
    "host_list_members",
    "host_sql_query",
    "host_sql_explain",
    "host_sql_plans",
    "host_ifs_limits",
    "host_ifs_list",
    "host_ifs_read",
    "host_ifs_write",
    "host_ifs_mkdir",
    "host_ifs_rename",
    "host_ifs_delete",
    "host_spool_read",
    "host_spool_html",
    "host_spool_pdf",
    "host_spool_delete",
    "host_dtaq_attributes",
    "host_dtaq_send",
    "host_dtaq_receive",
    "host_dtaq_create",
    "host_dtaq_clear",
    "host_dtaq_delete",
    "host_action",
    "host_program_call",
    "host_pcml_parse",
    "host_pcml_call",
];

/// Outcome of dispatching one parsed JSON-RPC 2.0 request/notification.
pub(crate) enum DispatchOutcome {
    NotificationAccepted,
    Revoked,
    Reply(RpcResponse),
}

pub(super) fn routes(api: Api) -> Router {
    Router::new().route("/mcp", post(handle)).with_state(api)
}

/// Streamable HTTP MCP transport mounted at `/mcp` (`POST` single+batch, `GET` SSE, `DELETE` teardown).
pub(super) fn streamable_routes(api: Api) -> Router {
    Router::new()
        .route(
            "/mcp",
            post(handle_streamable)
                .get(handle_streamable_sse)
                .delete(handle_streamable_delete),
        )
        .with_state(api)
}

async fn handle_streamable(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    let principal = match access.require() {
        Ok(principal) => principal,
        Err(error) => return error.into_response(),
    };
    let content_type = access::one_header(request.headers(), header::CONTENT_TYPE)
        .ok()
        .flatten()
        .and_then(|value| value.split(';').next())
        .map(str::trim);
    if !content_type.is_some_and(|mime| mime.eq_ignore_ascii_case("application/json")) {
        return api.publish(&principal, ApiError::BadRequest.into_response());
    }
    let existing_session = access::one_header(request.headers(), HEADER_MCP_SESSION_ID)
        .ok()
        .flatten()
        .map(str::to_owned);
    let bytes = match to_bytes(request.into_body(), MAX_MCP_BODY).await {
        Ok(bytes) => bytes,
        Err(_) => return api.publish(&principal, ApiError::Large.into_response()),
    };
    let payload = match parse_streamable_payload(&bytes) {
        Ok(payload) => payload,
        Err(err_reply) => return api.publish(&principal, json(StatusCode::OK, err_reply)),
    };

    let mut is_initialize = false;
    let mut response = match payload {
        StreamablePayload::Single(Ok(rpc)) => {
            is_initialize = rpc.method == "initialize";
            match dispatch(&api, &principal, rpc).await {
                DispatchOutcome::NotificationAccepted => StatusCode::ACCEPTED.into_response(),
                DispatchOutcome::Revoked => return ApiError::Unauthorized.into_response(),
                DispatchOutcome::Reply(reply) => json(StatusCode::OK, reply),
            }
        }
        StreamablePayload::Single(Err(err_reply)) => json(StatusCode::OK, err_reply),
        StreamablePayload::Batch(items) => {
            let mut replies = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Ok(rpc) => {
                        if rpc.method == "initialize" {
                            is_initialize = true;
                        }
                        match dispatch(&api, &principal, rpc).await {
                            DispatchOutcome::NotificationAccepted => {}
                            DispatchOutcome::Revoked => {
                                return ApiError::Unauthorized.into_response();
                            }
                            DispatchOutcome::Reply(reply) => replies.push(reply),
                        }
                    }
                    Err(err_reply) => replies.push(err_reply),
                }
            }
            if replies.is_empty() {
                StatusCode::ACCEPTED.into_response()
            } else {
                json(StatusCode::OK, replies)
            }
        }
    };

    let session_id = existing_session.or_else(|| {
        if is_initialize {
            random_handle().ok().inspect(|sid| register_session_id(sid))
        } else {
            None
        }
    });
    if let Some(sid) = session_id
        && let Ok(val) = HeaderValue::from_str(&sid)
    {
        response.headers_mut().insert(HEADER_MCP_SESSION_ID, val);
    }
    api.publish(&principal, response)
}

async fn handle_streamable_sse(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
) -> Response {
    let principal = match access.require() {
        Ok(principal) => principal,
        Err(error) => return error.into_response(),
    };
    let mut response = Response::new(Body::from(": connected\n\n"));
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    api.publish(&principal, response)
}

async fn handle_streamable_delete(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    let principal = match access.require() {
        Ok(principal) => principal,
        Err(error) => return error.into_response(),
    };
    if let Ok(Some(sid)) = access::one_header(request.headers(), HEADER_MCP_SESSION_ID) {
        remove_session_id(sid);
    }
    api.publish(&principal, StatusCode::NO_CONTENT.into_response())
}

async fn handle(
    State(api): State<Api>,
    Extension(access): Extension<Access>,
    request: Request,
) -> Response {
    let principal = match access.require() {
        Ok(principal) => principal,
        Err(error) => return error.into_response(),
    };
    let content_type = access::one_header(request.headers(), header::CONTENT_TYPE)
        .ok()
        .flatten()
        .and_then(|value| value.split(';').next())
        .map(str::trim);
    if !content_type.is_some_and(|mime| mime.eq_ignore_ascii_case("application/json")) {
        return api.publish(&principal, ApiError::BadRequest.into_response());
    }
    let bytes = match to_bytes(request.into_body(), MAX_MCP_BODY).await {
        Ok(bytes) => bytes,
        Err(_) => return api.publish(&principal, ApiError::Large.into_response()),
    };
    let rpc = match parse_request(&bytes) {
        Ok(rpc) => rpc,
        Err(err_reply) => return api.publish(&principal, json(StatusCode::OK, err_reply)),
    };
    match dispatch(&api, &principal, rpc).await {
        DispatchOutcome::NotificationAccepted => {
            api.publish(&principal, StatusCode::ACCEPTED.into_response())
        }
        DispatchOutcome::Revoked => ApiError::Unauthorized.into_response(),
        DispatchOutcome::Reply(reply) => api.publish(&principal, json(StatusCode::OK, reply)),
    }
}

/// Dispatch one validated JSON-RPC 2.0 request against `Api` under `principal`.
/// Shared between HTTP (`POST /api/mcp`) and stdio (`T13.mcp-stdio`).
pub(crate) async fn dispatch(api: &Api, principal: &Principal, rpc: RpcRequest) -> DispatchOutcome {
    let Some(id) = rpc.id else {
        // Omitted `id` is a JSON-RPC 2.0 notification (including `notifications/initialized`).
        return DispatchOutcome::NotificationAccepted;
    };

    match rpc.method.as_str() {
        "notifications/initialized" => DispatchOutcome::Reply(RpcResponse::error(
            id.into_json(),
            ERR_INVALID_REQUEST,
            "Invalid Request",
        )),
        "initialize" => DispatchOutcome::Reply(RpcResponse::ok(id, initialize_result())),
        "ping" => DispatchOutcome::Reply(RpcResponse::ok(id, json!({}))),
        "tools/list" => DispatchOutcome::Reply(RpcResponse::ok(id, tool_catalog())),
        "tools/call" => {
            let params_val = match rpc.params {
                Some(v) => v,
                None => {
                    return DispatchOutcome::Reply(RpcResponse::error(
                        id.into_json(),
                        ERR_INVALID_PARAMS,
                        "Invalid params",
                    ));
                }
            };
            let params: CallToolParams = match serde_json::from_value(params_val) {
                Ok(p) => p,
                Err(_) => {
                    return DispatchOutcome::Reply(RpcResponse::error(
                        id.into_json(),
                        ERR_INVALID_PARAMS,
                        "Invalid params",
                    ));
                }
            };
            if !KNOWN_TOOLS.contains(&params.name.as_str()) {
                return DispatchOutcome::Reply(RpcResponse::error(
                    id.into_json(),
                    ERR_INVALID_PARAMS,
                    "Unknown tool",
                ));
            }
            let args = match params.arguments {
                None => Value::Object(serde_json::Map::new()),
                Some(Value::Object(map)) => Value::Object(map),
                Some(_) => {
                    return DispatchOutcome::Reply(RpcResponse::error(
                        id.into_json(),
                        ERR_INVALID_PARAMS,
                        "Invalid params",
                    ));
                }
            };
            match call_tool(api, principal, &params.name, args).await {
                ToolOutcome::Revoked => DispatchOutcome::Revoked,
                ToolOutcome::Result(result) => DispatchOutcome::Reply(RpcResponse::ok(
                    id,
                    serde_json::to_value(result).unwrap_or_else(|_| json!({ "isError": true })),
                )),
            }
        }
        _ => DispatchOutcome::Reply(RpcResponse::error(
            id.into_json(),
            ERR_METHOD_NOT_FOUND,
            "Method not found",
        )),
    }
}

enum ToolOutcome {
    Revoked,
    Result(CallToolResult),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HandleArgs {
    handle: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TerminalInputArgs {
    handle: String,
    version: String,
    action: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TerminalSendKeyArgs {
    handle: String,
    action: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TerminalWaitScreenArgs {
    handle: String,
    text: String,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TerminalSetFieldsArgs {
    handle: String,
    actions: Vec<Value>,
}

async fn fetch_snapshot_json(api: &Api, principal: &Principal, handle: &str) -> Result<Value, Response> {
    let resp = terminals::call_snapshot(api.clone(), principal.clone(), handle.to_owned()).await;
    if !resp.status().is_success() {
        return Err(resp);
    }
    let bytes = to_bytes(resp.into_body(), MAX_MCP_TOOL_REPLY)
        .await
        .map_err(|_| ApiError::Unavailable.into_response())?;
    serde_json::from_slice(&bytes).map_err(|_| ApiError::Unavailable.into_response())
}

fn snapshot_input_version(snapshot: &Value) -> Option<String> {
    let view = snapshot.get("view")?;
    if view.is_null() {
        return None;
    }
    if snapshot.get("protocol").and_then(Value::as_str) == Some("vt")
        && let Some(input_ver) = view.get("input_version").and_then(Value::as_str)
    {
        return Some(input_ver.to_owned());
    }
    view.get("version")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn snapshot_contains_text(snapshot: &Value, needle: &str) -> bool {
    if let Some(lines) = snapshot.get("text").and_then(Value::as_array)
        && lines
            .iter()
            .filter_map(Value::as_str)
            .any(|line| line.contains(needle))
    {
        return true;
    }
    if let Some(text) = snapshot.get("text").and_then(Value::as_str)
        && text.contains(needle)
    {
        return true;
    }
    let Some(view) = snapshot.get("view").filter(|v| !v.is_null()) else {
        return false;
    };
    let Some(cells) = view.get("cells").and_then(Value::as_array) else {
        return false;
    };
    let cols = view
        .get("cols")
        .and_then(Value::as_u64)
        .map(|c| c as usize)
        .unwrap_or(0);
    let chunk_size = if cols > 0 { cols } else { cells.len().max(1) };
    let mut screen_lines = Vec::new();
    for row in cells.chunks(chunk_size) {
        let mut line = String::with_capacity(row.len());
        for cell in row {
            let Some(arr) = cell.as_array() else {
                line.push(' ');
                continue;
            };
            let width = arr.get(1).and_then(Value::as_u64).unwrap_or(1);
            if width == 0 {
                continue;
            }
            match arr.first().and_then(Value::as_str) {
                Some(ch) if !ch.is_empty() => line.push_str(ch),
                _ => line.push(' '),
            }
        }
        if line.contains(needle) {
            return true;
        }
        screen_lines.push(line);
    }
    needle.contains('\n') && screen_lines.join("\n").contains(needle)
}

fn json_request(body: Value) -> Result<Request, ApiError> {
    let bytes = serde_json::to_vec(&body).map_err(|_| ApiError::BadRequest)?;
    Request::builder()
        .method("POST")
        .uri("/internal")
        .header(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )
        .body(Body::from(bytes))
        .map_err(|_| ApiError::Unavailable)
}

async fn call_tool(api: &Api, principal: &Principal, name: &str, args: Value) -> ToolOutcome {
    let response: Response = match name {
        "settings_list_configuration" => {
            match serde_json::from_value::<settings::Selection>(args) {
                Ok(selection) => settings::configuration_snapshot(api, principal, selection)
                    .await
                    .unwrap_or_else(IntoResponse::into_response),
                Err(_) => ApiError::BadRequest.into_response(),
            }
        }
        "terminal_connect" => match json_request(args) {
            Ok(req) => terminals::call_start(api.clone(), principal.clone(), req).await,
            Err(err) => err.into_response(),
        },
        "terminal_list" => match serde_json::from_value::<EmptyArgs>(args) {
            Ok(_) => terminals::call_list(api.clone(), principal.clone()).await,
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "terminal_snapshot" => match serde_json::from_value::<HandleArgs>(args) {
            Ok(HandleArgs { handle }) => {
                terminals::call_snapshot(api.clone(), principal.clone(), handle).await
            }
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "terminal_input" => match serde_json::from_value::<TerminalInputArgs>(args) {
            Ok(TerminalInputArgs {
                handle,
                version,
                action,
            }) => match json_request(json!({ "version": version, "action": action })) {
                Ok(req) => terminals::call_input(api.clone(), principal.clone(), handle, req).await,
                Err(err) => err.into_response(),
            },
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "terminal_disconnect" => match serde_json::from_value::<HandleArgs>(args) {
            Ok(HandleArgs { handle }) => {
                terminals::call_disconnect(api.clone(), principal.clone(), handle).await
            }
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "terminal_send_key" => match serde_json::from_value::<TerminalSendKeyArgs>(args) {
            Ok(TerminalSendKeyArgs { handle, action }) => {
                match fetch_snapshot_json(api, principal, &handle).await {
                    Ok(snap) => {
                        let version = snapshot_input_version(&snap).unwrap_or_default();
                        match json_request(json!({ "version": version, "action": action })) {
                            Ok(req) => {
                                terminals::call_input(api.clone(), principal.clone(), handle, req)
                                    .await
                            }
                            Err(err) => err.into_response(),
                        }
                    }
                    Err(resp) => resp,
                }
            }
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "terminal_wait_screen" => match serde_json::from_value::<TerminalWaitScreenArgs>(args) {
            Ok(TerminalWaitScreenArgs {
                handle,
                text,
                timeout_ms,
            }) => {
                let limit_ms = timeout_ms.unwrap_or(5_000).clamp(100, 30_000);
                let deadline = tokio::time::Instant::now() + Duration::from_millis(limit_ms);
                loop {
                    match fetch_snapshot_json(api, principal, &handle).await {
                        Ok(snap) => {
                            if snapshot_contains_text(&snap, &text) {
                                break json(StatusCode::OK, json!({ "matched": true, "snapshot": snap }));
                            }
                            if tokio::time::Instant::now() >= deadline {
                                break json(StatusCode::OK, json!({ "matched": false, "snapshot": snap }));
                            }
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                        Err(resp) => break resp,
                    }
                }
            }
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "terminal_set_fields" => match serde_json::from_value::<TerminalSetFieldsArgs>(args) {
            Ok(TerminalSetFieldsArgs { handle, actions }) => {
                if actions.is_empty() || actions.len() > 64 {
                    ApiError::BadRequest.into_response()
                } else {
                    let mut last_resp = json(StatusCode::OK, json!({ "applied": 0 }));
                    let mut applied = 0usize;
                    for action in actions {
                        let snap = match fetch_snapshot_json(api, principal, &handle).await {
                            Ok(s) => s,
                            Err(resp) => {
                                last_resp = resp;
                                break;
                            }
                        };
                        let version = snapshot_input_version(&snap).unwrap_or_default();
                        let req = match json_request(json!({ "version": version, "action": action })) {
                            Ok(r) => r,
                            Err(err) => {
                                last_resp = err.into_response();
                                break;
                            }
                        };
                        let resp =
                            terminals::call_input(api.clone(), principal.clone(), handle.clone(), req)
                                .await;
                        if !resp.status().is_success() {
                            last_resp = resp;
                            break;
                        }
                        applied += 1;
                        last_resp = json(StatusCode::OK, json!({ "applied": applied }));
                    }
                    last_resp
                }
            }
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "printer_list" => match serde_json::from_value::<EmptyArgs>(args) {
            Ok(_) => printers::call_list(api.clone(), principal.clone()).await,
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "printer_connect" => match json_request(args) {
            Ok(req) => printers::call_start(api.clone(), principal.clone(), req).await,
            Err(err) => err.into_response(),
        },
        "printer_snapshot" => match serde_json::from_value::<HandleArgs>(args) {
            Ok(HandleArgs { handle }) => {
                printers::call_snapshot(api.clone(), principal.clone(), handle).await
            }
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "printer_disconnect" => match serde_json::from_value::<HandleArgs>(args) {
            Ok(HandleArgs { handle }) => {
                printers::call_disconnect(api.clone(), principal.clone(), handle).await
            }
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "host_attributes" => delegate_host(api, principal, args, host::attributes).await,
        "host_signon_verify" => delegate_host(api, principal, args, host::signon_verify).await,
        "host_command" => delegate_host(api, principal, args, host::command).await,
        "host_list_objects" => delegate_host(api, principal, args, host::list_objects).await,
        "host_list_users" => delegate_host(api, principal, args, host::list_users).await,
        "host_list_jobs" => delegate_host(api, principal, args, host::list_jobs).await,
        "host_list_spools" => delegate_host(api, principal, args, host::list_spools).await,
        "host_list_members" => delegate_host(api, principal, args, host::list_members).await,
        "host_sql_query" => delegate_host(api, principal, args, host::sql_query).await,
        "host_sql_explain" => delegate_host(api, principal, args, host::sql_explain).await,
        "host_sql_plans" => delegate_host(api, principal, args, host::sql_plans).await,
        "host_ifs_limits" => match serde_json::from_value::<EmptyArgs>(args) {
            Ok(_) => {
                host::ifs_limits(
                    State(api.clone()),
                    Extension(Access::from_principal(principal.clone())),
                )
                .await
            }
            Err(_) => ApiError::BadRequest.into_response(),
        },
        "host_ifs_list" => delegate_host(api, principal, args, host::ifs_list).await,
        "host_ifs_read" => delegate_host(api, principal, args, host::ifs_read).await,
        "host_ifs_write" => delegate_host(api, principal, args, host::ifs_write).await,
        "host_ifs_mkdir" => delegate_host(api, principal, args, host::ifs_mkdir).await,
        "host_ifs_rename" => delegate_host(api, principal, args, host::ifs_rename).await,
        "host_ifs_delete" => delegate_host(api, principal, args, host::ifs_delete).await,
        "host_spool_read" => delegate_host(api, principal, args, host::spool_read).await,
        "host_spool_html" => delegate_host(api, principal, args, host::spool_html).await,
        "host_spool_pdf" => delegate_host(api, principal, args, host::spool_pdf).await,
        "host_spool_delete" => delegate_host(api, principal, args, host::spool_delete).await,
        "host_dtaq_attributes" => delegate_host(api, principal, args, host::dtaq_attributes).await,
        "host_dtaq_send" => delegate_host(api, principal, args, host::dtaq_send).await,
        "host_dtaq_receive" => delegate_host(api, principal, args, host::dtaq_receive).await,
        "host_dtaq_create" => delegate_host(api, principal, args, host::dtaq_create).await,
        "host_dtaq_clear" => delegate_host(api, principal, args, host::dtaq_clear).await,
        "host_dtaq_delete" => delegate_host(api, principal, args, host::dtaq_delete).await,
        "host_action" => delegate_host(api, principal, args, host::host_action).await,
        "host_program_call" => delegate_host(api, principal, args, host::program_call).await,
        "host_pcml_parse" => delegate_host(api, principal, args, host::pcml_parse).await,
        "host_pcml_call" => delegate_host(api, principal, args, host::pcml_call).await,
        _ => ApiError::BadRequest.into_response(),
    };

    response_to_tool_outcome(response).await
}

async fn delegate_host<F, Fut>(
    api: &Api,
    principal: &Principal,
    args: Value,
    handler: F,
) -> Response
where
    F: FnOnce(State<Api>, Extension<Access>, Request) -> Fut,
    Fut: std::future::Future<Output = Response>,
{
    match json_request(args) {
        Ok(req) => {
            handler(
                State(api.clone()),
                Extension(Access::from_principal(principal.clone())),
                req,
            )
            .await
        }
        Err(err) => err.into_response(),
    }
}

async fn response_to_tool_outcome(response: Response) -> ToolOutcome {
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        return ToolOutcome::Revoked;
    }
    let bytes = match to_bytes(response.into_body(), MAX_MCP_TOOL_REPLY).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return ToolOutcome::Result(CallToolResult::from_payload(
                json!({ "code": "UNAVAILABLE", "message": "応答の読み取りに失敗しました" }),
                true,
            ));
        }
    };
    let payload: Value = if bytes.is_empty() {
        json!({ "ok": status.is_success() })
    } else {
        serde_json::from_slice(&bytes).unwrap_or_else(
            |_| json!({ "code": "UNAVAILABLE", "message": "応答を解釈できませんでした" }),
        )
    };
    ToolOutcome::Result(CallToolResult::from_payload(payload, !status.is_success()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_catalog_matches_known_tools_exactly() {
        let catalog = tool_catalog();
        let tools = catalog["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), KNOWN_TOOLS.len());
        let names: Vec<&str> = tools
            .iter()
            .map(|t| t["name"].as_str().expect("tool name"))
            .collect();
        for known in KNOWN_TOOLS {
            assert!(
                names.contains(&known),
                "KNOWN_TOOLS entry missing from catalog: {known}"
            );
        }
    }

    #[test]
    fn streamable_payload_accepts_single_and_batch_and_rejects_empty_batch() {
        let single =
            parse_streamable_payload(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).unwrap();
        assert!(matches!(single, StreamablePayload::Single(Ok(_))));

        let batch = parse_streamable_payload(
            br#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"}]"#,
        )
        .unwrap();
        match batch {
            StreamablePayload::Batch(items) => assert_eq!(items.len(), 2),
            _ => panic!("expected batch"),
        }

        assert!(parse_streamable_payload(b"[]").is_err());
    }

    #[test]
    fn snapshot_input_version_uses_view_version_and_vt_input_version() {
        let tn5250 = json!({
            "state": "open",
            "view": { "version": "12" }
        });
        assert_eq!(snapshot_input_version(&tn5250).as_deref(), Some("12"));

        let tn3270 = json!({
            "state": "open",
            "protocol": "tn3270",
            "view": { "version": "7" }
        });
        assert_eq!(snapshot_input_version(&tn3270).as_deref(), Some("7"));

        let vt = json!({
            "state": "open",
            "protocol": "vt",
            "view": { "version": "5", "input_version": "vt-9" }
        });
        assert_eq!(snapshot_input_version(&vt).as_deref(), Some("vt-9"));

        let vt_fallback = json!({
            "state": "open",
            "protocol": "vt",
            "view": { "version": "5" }
        });
        assert_eq!(snapshot_input_version(&vt_fallback).as_deref(), Some("5"));
    }

    #[test]
    fn snapshot_contains_text_reads_view_cells_and_legacy_text() {
        let snap = json!({
            "state": "open",
            "view": {
                "version": "1",
                "rows": 2,
                "cols": 6,
                "cells": [
                    ["S", 1, 0, 0], ["I", 1, 0, 0], ["G", 1, 0, 0], ["N", 1, 0, 0], [null, 1, 0, 0], ["!", 1, 0, 0],
                    ["漢", 2, 0, 0], [null, 0, 0, 0], ["O", 1, 0, 0], ["K", 1, 0, 0], [null, 1, 0, 0], [null, 1, 0, 0]
                ]
            }
        });
        assert!(snapshot_contains_text(&snap, "SIGN !"));
        assert!(snapshot_contains_text(&snap, "漢OK"));
        assert!(snapshot_contains_text(&snap, "SIGN !\n漢OK"));
        assert!(!snapshot_contains_text(&snap, "MISSING"));

        let legacy = json!({ "text": ["line one", "line two"] });
        assert!(snapshot_contains_text(&legacy, "two"));
    }

    #[test]
    fn streamable_session_tracking_registers_removes_and_bounds() {
        let id = "test-session-tracking-id";
        register_session_id(id);
        assert!(remove_session_id(id));
        assert!(!remove_session_id(id));
    }
}
