# Design: 20261212-native-mcp-http

## 1. Module Layout
- `crates/server/src/application/mcp/protocol.rs`:
  - Pure JSON-RPC 2.0 & MCP (`"2025-03-26"`) types:
    - `RpcId` (`Number(i64)` / `String(String)`). Parsed explicitly from a `serde_json::Map` so **omitted `id`** (notification) is strictly distinct from **`"id": null`** or boolean/object/array IDs (rejected as `-32600 Invalid Request`).
    - `RpcRequest` (`jsonrpc: "2.0"`, `id: Option<RpcId>`, `method: String`, `params: Option<Value>`, rejecting unknown top-level fields with `-32600`).
    - Notification vs request rules:
      - Omitted `id` (`notifications/initialized` or any other notification): returns `DispatchOutcome::NotificationAccepted` -> HTTP `202 Accepted` with empty body.
      - Present `id` on `notifications/initialized`: rejected with `-32600` (notification cannot carry an `id`).
      - Present `id` on unknown method: rejected with `-32601 Method not found`.
    - `RpcResponse` (`jsonrpc: "2.0"`, `id: Value`, `result` or `error: RpcError { code, message }`).
    - `CallToolParams { name: String, arguments: Option<Value> }` (`#[serde(deny_unknown_fields)]`).
    - `CallToolResult { content: Vec<TextContent>, structured_content: Value, is_error: bool }` (serialized with `#[serde(rename_all = "camelCase")]`).
  - Standard error codes: `-32700` (Parse error), `-32600` (Invalid Request, including JSON-RPC batch arrays, non-objects, wrong `jsonrpc`, unknown top-level fields, or `"id": null`), `-32601` (Method not found), `-32602` (Invalid params / unknown tool / malformed `tools/call` params or non-object `arguments`).
  - `tool_catalog() -> Vec<ToolDefinition>` defining all 13 native tools with strict `inputSchema` objects.
- `crates/server/src/application/mcp/mod.rs`:
  - `pub(super) fn routes(api: Api) -> Router`: mounts `POST /mcp` (becomes `POST /api/mcp` under `/api`).
  - `handle(State(api), Extension(access), request) -> Response`:
    1. Enforces `access.require()` (`401` if unauthenticated).
    2. Validates single `Content-Type` header via `access::one_header`, splitting on `;` and requiring `trim().eq_ignore_ascii_case("application/json")` (matching `application/mod.rs`), returning `400 INVALID_REQUEST` otherwise.
    3. Reads body with `MAX_MCP_BODY = 64 * 1024`, returning `413 TOO_LARGE` if exceeded.
    4. Parses JSON (`-32700` on invalid UTF-8/JSON) and validates the JSON-RPC 2.0 object envelope (`-32600` on batch arrays, non-objects, wrong `jsonrpc`, unknown fields, or invalid/null `id`). Early `-32700`/`-32600` JSON-RPC error responses are gated through `api.publish(&principal, ...)` so post-auth grant revocation returns HTTP `401`.
    5. Calls `pub(crate) async fn dispatch(api: &Api, principal: &Principal, rpc: RpcRequest) -> DispatchOutcome` (shared with upcoming `T13.mcp-stdio`).
    6. Maps `DispatchOutcome`:
       - `NotificationAccepted` -> `api.publish(&principal, StatusCode::ACCEPTED.into_response())` (empty body, `202`).
       - `Revoked` -> `ApiError::Unauthorized.into_response()` (HTTP `401`, never HTTP `200`).
       - `Reply(rpc_response)` -> `api.publish(&principal, json(StatusCode::OK, rpc_response))`.
- `crates/server/src/application/mod.rs`:
  - Add `mod mcp;` and merge `mcp::routes(self.clone())` into `Api::routes`.
- Minimal `pub(super)` entrypoints in existing modules so `mcp/mod.rs` delegates in-process with zero duplication:
  - `access.rs`: `Access::from_principal(principal: Principal) -> Self`.
  - `settings.rs`: `pub(super) async fn configuration_snapshot(api: &Api, principal: &Principal, selection: Selection) -> Result<Response, ApiError>` (reusing `read` + `SettingsApi::admit` + `Selection::scope` + `store.configuration` + `Api::publish`).
  - `terminals.rs`: `pub(super) async fn call_list / call_start / call_snapshot / call_input / call_disconnect` (reusing exact `find`/`reserve_http`/`claim`/`publish_entry`/`publish_list`/`disconnect` paths).
  - `host/mod.rs`: re-export `pub(super) use ops::{attributes, signon_verify};` and `pub(super) use services::{command, ifs_list, ifs_read, list_objects, sql_query};` so sibling `application::mcp` can call them directly.

## 2. In-Process Tool Delegation & Response Conversion (AC3, AC4, AC5)
- `dispatch_tool_call(api, principal, name, arguments)`:
  1. Validates tool `name` against the 13 known tools (unknown tool -> JSON-RPC `-32602`).
  2. Validates `arguments` is a JSON object (default `{}` if omitted; non-object -> JSON-RPC `-32602`).
  3. Consistent argument-validation boundary across all 13 tools:
     - JSON-RPC `-32602` is reserved for MCP `tools/call` envelope errors (invalid `params`, unknown `name`, non-object `arguments`).
     - Any tool-specific argument error (missing/invalid/unknown fields inside `arguments`, whether validated in `mcp/mod.rs` for `settings_list_configuration`/`terminal_*` or inside the delegated `host_*`/`terminals` handler) is converted consistently into `CallToolResult { is_error: true, structured_content: { "code": "INVALID_REQUEST", ... } }`.
  4. For `terminal_input`, `mcp/mod.rs` extracts `handle` (for the path parameter) and serializes only `{ version, action }` into the synthetic `axum::extract::Request` body (so `InputCommand`'s `#[serde(deny_unknown_fields)]` receives the exact expected schema). For `terminal_connect` and `host_*`, `arguments` is serialized directly into the synthetic request body (`Content-Type: application/json`).
  5. Calls the existing domain handler with `Access::from_principal(principal.clone())` and reads the bounded response body (`MAX_MCP_TOOL_REPLY = 8 * 1024 * 1024`).
  6. Checks HTTP status of the delegated response:
     - If `status == StatusCode::UNAUTHORIZED`: returns `DispatchOutcome::Revoked` (so HTTP `POST /api/mcp` returns HTTP `401`, never leaking a JSON-RPC `200` to a revoked grant).
     - Otherwise parses JSON payload (all 13 delegated handlers, including `terminals::disconnect` which returns `200 OK` `{"state":"closed"}`, emit JSON):
       - `status.is_success()` -> `CallToolResult { is_error: false, structured_content: payload, content: [TextContent(serialized)] }`.
       - `!status.is_success()` -> `CallToolResult { is_error: true, structured_content: payload, content: [TextContent(serialized)] }` (preserving the exact safe error classification from `ApiError` / `terminal::Error` / `HostApiError`).
  7. Final `RpcResponse` is published through `api.publish(&principal, ...)`.

## 3. 13 Native MCP Tools
1. `settings_list_configuration`: `{ scope?: "personal"|"shared", owner?: string }` -> `{ version, configuration: { systems, sessions } }`.
2. `terminal_connect`: `{ session: string, selection?: { scope?, owner? } }` -> `{ handle }`.
3. `terminal_list`: `{}` -> `[ { handle, label, protocol, state, ... } ]`.
4. `terminal_snapshot`: `{ handle: string }` -> masked/versioned screen snapshot JSON.
5. `terminal_input`: `{ handle: string, version: string, action: object }` -> updated screen/mutation JSON (`handle` extracted for path; `{ version, action }` passed to `terminals::call_input`).
6. `terminal_disconnect`: `{ handle: string }` -> `{"state":"closed"}` (exact `terminals::disconnect` `200 OK` payload).
7. `host_attributes`: same schema as `POST /api/host/attributes`.
8. `host_signon_verify`: same schema as `POST /api/host/signon/verify`.
9. `host_command`: same schema as `POST /api/host/command`.
10. `host_list_objects`: same schema as `POST /api/host/lists/objects`.
11. `host_sql_query`: same schema as `POST /api/host/sql/query`.
12. `host_ifs_list`: same schema as `POST /api/host/ifs/list`.
13. `host_ifs_read`: same schema as `POST /api/host/ifs/read`.

## 4. Acceptance Traceability
- AC1: `access::check` + `Access::require` + strict `Content-Type` (`400`) + `MAX_MCP_BODY` (`413`) + JSON-RPC error codes (`-32700`/`-32600`/`-32601`/`-32602`, batch & `id: null` rejected) + `protect_headers` (`no-store`, `nosniff`).
- AC2: `mcp/protocol.rs` & `mcp/mod.rs` implementing `initialize`, `notifications/initialized` (`202` empty), other notifications (`202`), `ping`, `tools/list`, `tools/call`.
- AC3: In-process delegation to `settings`, `terminals`, and `host` covering all 13 tools.
- AC4: Reuses `Selection`/scope/owner authorization, `HostTrust` TLS fail-closed, `Zeroizing` credentials, 5250 hidden-field masking, and consistent `isError: true` safe error classifications.
- AC5: Reuses `host::Registry` cancellation & socket-before-permit drop order, `terminal::Registry` retirement + `publish_entry`/`publish_list` (`Api::publish_for`), `DispatchOutcome::Revoked` -> HTTP `401`, and `Api::publish` on all responses including early parse/envelope errors.
- AC6: `crates/server/tests/mcp_http.rs` loopback integration tests + `cargo test -p ts5250-server` + `aidev smoke` (under Xvfb `DISPLAY`) + `docs/migration/progress.json` (`T13.mcp-http` -> `accepted` with prior snapshot).
