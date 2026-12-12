# Research: 20261212-native-mcp-http

## 1. Existing HTTP Boundary (`crates/server/src/application/access.rs`)
- `access::check` runs before Axum routing on all `/api/*` routes:
  - Validates single `Host` matching loopback authority and `Origin` (if present) matching `http://<authority>`; mismatches return `403 InvalidBoundary`.
  - Extracts `Authorization: Bearer <token>` or session cookie (`400 BadRequest` on malformed `Authorization` or duplicate/conflicting credentials).
  - In `Local` mode: `Bearer` returns `401`; non-safe methods (`POST`, `DELETE`) require matching `Origin` (`403` otherwise).
  - In `Authenticated` mode: valid `Bearer` authenticates without requiring `Origin`; invalid/revoked `Bearer` returns `401`; unauthenticated/cookie `POST` without `Origin` returns `403`, and with matching `Origin` reaches `Access::require()` -> `401`.
  - `protect_headers` sets `Cache-Control: no-store` and `X-Content-Type-Options: nosniff` on every response.

## 2. In-Process Delegation to Existing `Api` Owners
- All 13 target MCP tools map 1-to-1 to existing `ts5250-server` handlers in `settings`, `terminals`, and `host`:
  - `settings_list_configuration` -> `settings::configuration` (returns `{ version, configuration: { systems, sessions } }`)
  - `terminal_connect` -> `terminals::start` (accepts `{ session, selection }`, returns `202 { handle }`)
  - `terminal_list` -> `terminals::list` (returns `200 [{ handle, label, protocol, state, ... }]`)
  - `terminal_snapshot` -> `terminals::snapshot` (returns `200` masked/versioned screen snapshot)
  - `terminal_input` -> `terminals::input` (accepts `{ version, action }`, returns `200` mutation/snapshot)
  - `terminal_disconnect` -> `terminals::disconnect` (returns `200`/`204` after `wait_closed` + `forget_closed`)
  - `host_attributes` -> `host::ops::attributes`
  - `host_signon_verify` -> `host::ops::signon_verify`
  - `host_command` -> `host::services::command`
  - `host_list_objects` -> `host::services::list_objects`
  - `host_sql_query` -> `host::services::sql_query`
  - `host_ifs_list` -> `host::services::ifs_list`
  - `host_ifs_read` -> `host::services::ifs_read`
- Delegating directly in-process to these existing `Api` handlers (preserving `Principal`, `SettingsApi`, `terminal::Registry`, `host::Registry`, `publish_entry`/`publish_list` via `Api::publish_for`, and `Api::publish`) eliminates duplicate authorization/TLS/cancellation/masking code and gives `T13.mcp-stdio` a shared `mcp::dispatch(&api, &principal, req)` engine.
