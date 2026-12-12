# Task Results: 20261212-native-mcp-http

## T1
- Added `crates/server/src/application/mcp/protocol.rs` (strict JSON-RPC 2.0 parsing with omitted-`id` vs `"id": null` distinction, batch rejection, MCP `"2025-03-26"` lifecycle & 13-tool JSON Schema catalog) and `crates/server/src/application/mcp/mod.rs` (`POST /api/mcp`, strict `Content-Type`, `MAX_MCP_BODY = 64 KiB`, in-process delegation to `settings`/`terminals`/`host`, `DispatchOutcome::Revoked` -> HTTP `401`, `Api::publish` gating).
- Mounted `mcp::routes` in `crates/server/src/application/mod.rs` and added minimal `pub(super)` delegation entrypoints in `access.rs`, `settings.rs`, `terminals.rs`, `host/{mod,ops,services}.rs`.
- Verification: `cargo test -p ts5250-server --lib -j 2 --offline --locked` (52 passed, 0 failed), `cargo fmt -p ts5250-server -- --check`, and independent delegated T1 `taskcheck` (0 MUST / 0 SHOULD / 2 NIT).
