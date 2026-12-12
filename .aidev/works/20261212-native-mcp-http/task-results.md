# Task Results: 20261212-native-mcp-http

## T1
- Added `crates/server/src/application/mcp/protocol.rs` (strict JSON-RPC 2.0 parsing with omitted-`id` vs `"id": null` distinction, batch rejection, MCP `"2025-03-26"` lifecycle & 13-tool JSON Schema catalog) and `crates/server/src/application/mcp/mod.rs` (`POST /api/mcp`, strict `Content-Type`, `MAX_MCP_BODY = 64 KiB`, in-process delegation to `settings`/`terminals`/`host`, `DispatchOutcome::Revoked` -> HTTP `401`, `Api::publish` gating).
- Mounted `mcp::routes` in `crates/server/src/application/mod.rs` and added minimal `pub(super)` delegation entrypoints in `access.rs`, `settings.rs`, `terminals.rs`, `host/{mod,ops,services}.rs`.
- Verification: `cargo test -p ts5250-server --lib -j 2 --offline --locked` (52 passed, 0 failed), `cargo fmt -p ts5250-server -- --check`, and independent delegated T1 `taskcheck` (0 MUST / 0 SHOULD / 2 NIT).

## T2
- Added `crates/server/tests/mcp_http.rs` (4 integration test functions covering auth/Bearer/Origin/`Content-Type`/method/size rejection, JSON-RPC `-32700`/`-32600`/`-32601`/`-32602` including batch & `"id": null`, MCP lifecycle & 13-tool catalog, full 5250 terminal flow with hidden-field masking & cross-user isolation, all 7 host tools + scope isolation + TLS fail-closed + refusal secrecy, and Bearer revocation HTTP 401 + server shutdown cancellation).
- Verification: `cargo test -p ts5250-server -j 2 --offline --locked` (116 passed, 0 failed: 52 lib + 3 `account_init` + 5 `host_api` + 4 `mcp_http` + 52 `server`), `cargo fmt -p ts5250-server -- --check`, `DISPLAY=:98 aidev smoke` (pass, exit 0, 19 checks), and independent delegated `cross` taskcheck (0 MUST / 0 SHOULD / 1 NIT).

## T3
- Saved prior snapshot `docs/migration/snapshots/before-20261212-mcp-http.json`.
- Updated `docs/migration/progress.json` (`T13.mcp-http` -> `accepted`, `source_revision: dbf11faa3606b4b6639b5e7aa5343971f6a1d327`) and regenerated `docs/migration/progress.md`.
- Verification: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check` (`OK 72.5% / full 50.0%`), `python3 -I scripts/tests/test_migration_progress.py` (12 tests OK).
