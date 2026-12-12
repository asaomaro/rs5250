# Design: 20261212-native-host-api

## 1. Module Layout & Dependencies
- `crates/server/Cargo.toml`: Move `ts5250-hostserver = { path = "../hostserver", features = ["client"] }` from `[dev-dependencies]` to `[dependencies]`. `ts5250-hostserver` keeps its default/pure feature I/O-free.
- `crates/server/src/application/settings.rs`:
  - Add `hostserver: ts5250_hostserver::client::TlsTrust` to `HostTrust`, constructed in `HostTrust::from_der(der)` via `ts5250_hostserver::client::TlsTrust::from_der(&[der])`.
  - Add `pub(super) async fn resolve_host_target(api, principal, selection, system_id, use_stored_credential)` that:
    1. Acquires a settings slot (`owner.admit`) and resolves `actor` and `scope = selection.scope(&actor)?`.
    2. Authorizes `store.configuration(&actor, &scope)` and locates `system` by `system_id` (returning `404` if store is absent or system does not exist).
    3. Builds `HostTarget { host: Host::new(system.endpoint.host()), security: HostSecurity }` where `Security::Tls` requires `owner.trust` (`409` if unconfigured) and never falls back to plaintext; `system.endpoint.port` is ignored.
    4. If `use_stored_credential` is true: rejects non-`Scope::Shared` (`400`), calls `store.resolve_shared_credential(&actor, &system_id, env_provider)` (returning `403` if forbidden, `409` if `Ok(None)`, `503` on `MissingKey`/`SecretUnavailable`/`SecretAuthentication`).
- `crates/server/src/application/host/` (new submodule wired in `crates/server/src/application/mod.rs`):
  - `mod.rs`: `Registry` (bounded concurrency `Semaphore` of `MAX_HOST_OPERATIONS = 16`, active operation cancellation map keyed by `GrantId`), `routes(api)`, request admission, cancellation guard, `Api::publish` gating, response headers (`Cache-Control: no-store`, `X-Content-Type-Options: nosniff`).
  - `error.rs`: `HostApiError` mapping `ClientError`, `OpenError`, `OperationError`, `ListFailure`, `DatabaseFailure`, `IfsFailure`, `PrintFailure`, `DataQueueFailure`, and local validation/auth/capacity/cancellation failures to fixed safe JSON payloads `{ "code", "message", "kind", "phase", "delivery", "host_return_code" }` with deterministic HTTP statuses.
  - `ops.rs`: Request/response DTOs (`#[serde(deny_unknown_fields)]`) and execution handlers for all 14 endpoints.
- `crates/server/src/application/mod.rs`:
  - Add `host: Arc<host::Registry>` field to `Api`.
  - Mount `host::routes(self.clone())` in `Api::routes`.
  - Call `self.host.cancel(ids)` in `Api::drain` and `Api::retire_grants`, and await `self.host.shutdown().await` in `Api::shutdown` (marking shutdown, signaling all active cancellations, and awaiting settlement of in-flight host operations alongside `terminals.shutdown()` and `printers.shutdown()`).

## 2. Lifecycle, Concurrency & Cancellation Ordering (AC5)
1. Handler extracts `Principal` via `access.require()` (`401` if unauthenticated).
2. Handler acquires `OwnedSemaphorePermit` from `api.host.slots.try_acquire_owned()` (`429 CAPACITY` if saturated).
3. Request JSON body is decoded with `decode_with_limit(request, MAX_HOST_BODY)` (`MAX_HOST_BODY = 64 * 1024`, `413` on overflow, `400` on invalid JSON / unknown fields).
4. Target `System` (and optional stored shared credential) is resolved via `settings::resolve_host_target(...)`.
5. To eliminate any registration/revocation race, the handler **first** registers a per-operation `tokio::sync::watch::Receiver<bool>` under `principal.grant()` in `api.host` (checking a `shutdown` flag atomically under the registry lock so post-shutdown registrations fail immediately with `503`), guarded by a RAII `OperationGuard` that removes the entry and notifies `shutdown()` waiters on drop.
6. Next, `let permit = api.authority.admit(&principal, None)?;` registers the active operation with `Authority`. If `Api::drain` or `Api::shutdown()` runs before `admit`, `admit` fails or the already-registered `cancel_rx` is already signaled.
7. Drop order is enforced lexically (inner scope):
   - Inner scope runs `tokio::select! { biased; _ = cancel_rx.wait_for(|&c| c) => Err(HostApiError::Cancelled), res = execute_op(...) => res }`.
   - When cancelled (via `Api::drain`, `Api::retire_grants`, `Api::shutdown`, or HTTP client disconnect dropping the handler future), `execute_op` and its owned `ts5250_hostserver` client/socket are dropped **first**, closing the TCP/TLS socket locally.
   - Only **after** the inner scope completes (socket dropped) are `OperationPermit`, `OperationGuard`, and `OwnedSemaphorePermit` dropped, guaranteeing `Api::drain` / logout and `Api::shutdown()` never complete while a hostserver socket is still open.
8. Response is finalized through `api.publish(&principal, response)` with `Cache-Control: no-store` and `X-Content-Type-Options: nosniff`.

## 3. Request / Response Contracts (All 14 Endpoints)

### Common Target & Credentials
- Every endpoint is `POST` + `application/json` under `/api/host/*`.
- Common target fields (`#[serde(deny_unknown_fields)]`):
  - `system: Identifier`
  - `selection: settings::Selection` (default `{}`)
  - `ports: Option<PortOverrides>` (`mapper_port: Option<NonZeroU16>`, `signon_port: Option<NonZeroU16>`, `service_port: Option<NonZeroU16>`). `/api/host/attributes` and `/api/host/signon/verify` reject `service_port.is_some()` with `400`.
  - `timeout_ms: Option<u64>`: server-bounded (`1..=60_000`, default `30_000`; `0` or `> 60_000` rejected fail-closed with `400`, whereas `dtaq/receive` `wait_seconds` is also rejected if `> 30` with `400`).
- Credentials (`HostCredentials`, required on all 13 IBM i-authenticated endpoints; forbidden on `/api/host/attributes`):
  - `user: String` (non-empty)
  - `password: Option<String>` (immediately moved into `Zeroizing<Vec<u8>>`)
  - `use_stored_credential: Option<bool>` (default `false`)
  - Exactly one of `password.is_some()` or `use_stored_credential == Some(true)` must be set (`400` otherwise).

### Endpoints
1. `POST /api/host/attributes`: Calls `client.attributes()`. Returns `{ "server_version", "server_level", "password_level", "mfa" }` (safe numeric/boolean metadata only; raw CCSID `EncodedText` job identifier is intentionally omitted).
2. `POST /api/host/signon/verify`: Calls `client.verify_signon(creds, None)`. Returns `{ "authenticated": true, "server_ccsid", "password_expiration_warning_days", "has_current_signon_date", "has_last_signon_date", "has_password_expiration_date" }` — never exposes `RawDate` bytes or truncates CP1106/1107/1108.
3. `POST /api/host/command`: Input `{ command: String, message_option?: "none"|"up_to_10"|"all" }`. Calls `CommandClient::run_command`, then `close()`. Returns `{ "return_code", "messages": [{ "id", "severity", "type_code", "text" }], "disposition" }`.
4. `POST /api/host/lists/objects`: Input `{ library, name, object_type?, max_entries?, page_size? }` (bounded `max_entries <= 1000`, `page_size <= 200`). Calls `CommandClient::list_objects`, then `close()`. Returns `{ "entries": [{ "name", "library", "object_type", "text" }], "completion", "cleanup" }`.
5. `POST /api/host/lists/users`: Input `{ selection?, max_entries?, page_size? }`. Calls `CommandClient::list_users`, then `close()`. Returns `{ "entries": [{ "profile", "text" }], "completion", "cleanup" }`.
6. `POST /api/host/lists/jobs`: Input `{ name?, user?, number?, status?, max_entries?, page_size? }`. Calls `CommandClient::list_jobs`, then `close()`. Returns `{ "entries": [{ "name", "user", "number", "status", "job_type", "subtype" }], "completion", "cleanup" }`.
7. `POST /api/host/lists/spools`: Input `{ user?, output_queue?, form_type?, user_data?, max_entries?, page_size? }`. Calls `CommandClient::list_spooled_files`, then `close()`. Returns `{ "entries": [{ "name", "job_name", "job_user", "job_number", "spool_number", "status", "pages", "output_queue", "output_queue_library", "user_data", "form_type" }], "completion", "cleanup" }`.
8. `POST /api/host/sql/query`: Input `{ sql: String, max_rows?: usize, ccsid?: u16 }` (`max_rows` default 200, max 1000). Opens `Database`, prepares, executes, fetches up to `max_rows`, closes result/statement/database. Returns `{ "columns": [{ "name", "type_code" }], "rows": [[Value]], "truncated": bool, "update_count": Option<u64> }`.
9. `POST /api/host/ifs/list`: Input `{ path: String, max_entries?: usize }` (max 1000). Opens `IfsClient`, lists directory pages up to `max_entries`, closes. Returns `{ "entries": [{ "name", "kind", "size" }], "truncated": bool }`.
10. `POST /api/host/ifs/read`: Input `{ path: String, mode?: "text"|"bytes", ccsid?: u16, max_bytes?: usize }` (`max_bytes` default 65536, max 262144). Opens `IfsClient`, reads text or base64 bytes, closes. Returns `{ "mode", "text" | "bytes_base64", "bytes_read", "ccsid", "eof": bool }`.
11. `POST /api/host/spool/read`: Input `{ job_name, job_user, job_number, spool_name, spool_number, max_bytes?: usize }` (`max_bytes` default 65536, max 262144). Opens `PrintClient`, reads spooled file bytes, closes. Returns `{ "bytes_base64", "bytes_read", "eof": bool, "cleanup" }`.
12. `POST /api/host/dtaq/attributes`: Input `{ library, name, ccsid?: u32 }`. Opens `DataQueueClient`, calls `attributes`, closes. Returns `{ "max_entry_length", "keyed", "key_length", "sender_id", "force_storage", "sequence", "description" }`.
13. `POST /api/host/dtaq/send`: Input `{ library, name, ccsid?: u32, data_base64: String, key_base64?: String }`. Opens `DataQueueClient`, sends entry, closes. Returns `{ "outcome" }`.
14. `POST /api/host/dtaq/receive`: Input `{ library, name, ccsid?: u32, peek?: bool, wait_seconds?: u32, key_order?: ..., key_base64?: String }` (`wait_seconds` `> 30` rejected fail-closed with `400`). Opens `DataQueueClient`, peeks or receives entry, closes. Returns `{ "status": "entry"|"empty", "data_base64"?, "key_base64"?, "sender_id"? }`.

## 4. Safe Error Classification & HTTP Status Mapping (AC4)
- `ClientErrorKind::InvalidConfig` and service-level input errors (`OperationError::Input`, `IfsFailureKind::Input`, `PrintFailureKind::Input`, `DataQueueFailureKind::Input`, `DatabaseFailureCause::Local(InvalidInput | Unsupported* | Overflow)`) -> `400 BAD_REQUEST` (`code: "INVALID_REQUEST"`)
- `ClientErrorKind::HostRejected`, `DatabaseFailureCause::SqlRejected`, and service refusals (`HostRefused`, `ProgramRefused`, `ApiRefused`) -> `422 UNPROCESSABLE_ENTITY` (`code: "HOST_REJECTED"`)
- `ClientErrorKind::Timeout` -> `504 GATEWAY_TIMEOUT` (`code: "HOST_TIMEOUT"`)
- `ClientErrorKind::Allocation | ClientErrorKind::Entropy` and `DatabaseFailureCause::Local(Allocation)` -> `503 SERVICE_UNAVAILABLE` (`code: "UNAVAILABLE"`)
- All other `ClientErrorKind` (`Resolve`, `Connect`, `Tls`, `UnexpectedEof`, `InvalidFrame`, `CorrelationMismatch`, `Limit`, `UnsupportedCapability`, `Closed`) and service protocol/response/work-limit/encoding failures -> `502 BAD_GATEWAY` (`code: "HOST_ERROR"`)
- Concurrency saturation -> `429 TOO_MANY_REQUESTS` (`code: "CAPACITY"`)
- `HostApiError::Cancelled` -> `503 SERVICE_UNAVAILABLE` (`code: "UNAVAILABLE"`), passed through on server `shutdown()` and overridden to `401`/`503` by `Api::publish` when the grant was revoked.
- Every host error response contains only fixed enum labels (`kind`, `phase`, `delivery`, optional numeric `host_return_code`) and never raw frames, credentials, env var names, or OS/DNS/TLS text.

## 5. Acceptance Traceability
- AC1: `host::routes` (`POST` only, `access::check`, `Access::require`, `Selection`, `deny_unknown_fields`, `no-store`/`nosniff`, `MAX_HOST_BODY`, `401`/`403`/`404`/`400`/`413`).
- AC2: `HostTrust::hostserver` + `settings::resolve_host_target` (saved `System` only, ignore `endpoint.port`, `409` on missing TLS trust, no plaintext fallback, `PortOverrides` validation).
- AC3: `host/ops.rs` implementing all 14 endpoints over `ts5250-hostserver::client`.
- AC4: `Zeroizing` credentials, `use_stored_credential` rules, `SignonReply` safe projection (no `RawDate` leak), `host/error.rs` safe classification and HTTP status mapping.
- AC5: `host::Registry` concurrency semaphore, server-clamped timeouts, `Authority::admit` `OperationPermit` dropped strictly after future/socket drop, `Api::drain`/`retire_grants`/`shutdown` cancellation, `Api::publish`.
- AC6: `crates/server/tests/host_api.rs` loopback integration suite covering auth/scope/role, TLS (valid/missing-trust/untrusted-CA/hostname-mismatch), cancellation (logout/revocation, shutdown, client disconnect), timeout/refusal/capacity/secrecy, and all 14 endpoints; `cargo test -p ts5250-server`, `aidev smoke`, and `docs/migration/progress.json` update for `T13.host-api`.
