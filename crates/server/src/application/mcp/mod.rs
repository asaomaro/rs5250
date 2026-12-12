//! Authorized MCP HTTP endpoint (`POST /api/mcp`) and shared in-process JSON-RPC dispatcher.
pub(crate) mod protocol;

use super::{
    Api, ApiError,
    access::{self, Access},
    host, json, settings, terminals,
};
use crate::authority::Principal;
use axum::{
    Extension, Router,
    body::{Body, to_bytes},
    extract::{Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use protocol::{
    CallToolParams, CallToolResult, ERR_INVALID_PARAMS, ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND,
    RpcRequest, RpcResponse, initialize_result, parse_request, tool_catalog,
};
use serde::Deserialize;
use serde_json::{Value, json};

const MAX_MCP_BODY: usize = 64 * 1024;
const MAX_MCP_TOOL_REPLY: usize = 8 * 1024 * 1024;

const KNOWN_TOOLS: [&str; 13] = [
    "settings_list_configuration",
    "terminal_connect",
    "terminal_list",
    "terminal_snapshot",
    "terminal_input",
    "terminal_disconnect",
    "host_attributes",
    "host_signon_verify",
    "host_command",
    "host_list_objects",
    "host_sql_query",
    "host_ifs_list",
    "host_ifs_read",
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
        "host_attributes" => delegate_host(api, principal, args, host::attributes).await,
        "host_signon_verify" => delegate_host(api, principal, args, host::signon_verify).await,
        "host_command" => delegate_host(api, principal, args, host::command).await,
        "host_list_objects" => delegate_host(api, principal, args, host::list_objects).await,
        "host_sql_query" => delegate_host(api, principal, args, host::sql_query).await,
        "host_ifs_list" => delegate_host(api, principal, args, host::ifs_list).await,
        "host_ifs_read" => delegate_host(api, principal, args, host::ifs_read).await,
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
