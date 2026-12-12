# Task Results: 20261212-native-host-api

## T1
- Added `ts5250-hostserver = { path = "../hostserver", features = ["client"] }` to `crates/server/Cargo.toml` `[dependencies]` (keeping `ts5250-hostserver` default/pure feature I/O-free).
- Added `HostTrust::hostserver` and `settings::resolve_host_target` in `crates/server/src/application/settings.rs`.
- Added `crates/server/src/application/host/{mod.rs,error.rs,ops.rs}` and integrated `host::Registry` into `Api` (`routes`, `drain`, `retire_grants`, `shutdown`).
- Verification: `cargo test -p ts5250-server --lib -j 2 --offline --locked` (50 passed, 0 failed) + `cargo fmt -p ts5250-server -- --check` + independent delegated T1 `taskcheck` (3 findings fixed).

## T2
- Added strict RFC 4648 base64 codec (`crates/server/src/application/host/base64.rs`) and all 12 service endpoints (`crates/server/src/application/host/services.rs`): `/api/host/command`, `/api/host/lists/{objects,users,jobs,spools}`, `/api/host/sql/query`, `/api/host/ifs/{list,read}`, `/api/host/spool/read`, `/api/host/dtaq/{attributes,send,receive}`.
- Wired all 14 `/api/host/*` routes in `crates/server/src/application/host/mod.rs` and added `From<&DatabaseFailure> for HostApiError`.
- Verification: `cargo test -p ts5250-server --lib -j 2 --offline --locked` (51 passed, 0 failed) + `cargo fmt -p ts5250-server -- --check`.

## T3
- Added `crates/server/tests/host_api.rs` (5 integration test functions covering auth/scope/role/missing-store/validation/stored-credentials, TLS valid + missing-trust 409 + untrusted CA / hostname mismatch without plaintext fallback, cancellation on logout + server shutdown + HTTP client disconnect, timeout 504 + host refusal 422 + 16-slot concurrency saturation 429 + secret non-disclosure, and end-to-end loopback execution of all 14 `/api/host/*` endpoints including IFS refusal 422 and `dtaq/receive` `wait_seconds > 30` 400).
- Verification: `cargo test -p ts5250-server -j 2 --offline --locked` (51 lib + 3 account_init + 5 host_api + 52 server = 111 passed, 0 failed), `cargo fmt -p ts5250-server -- --check`, `DISPLAY=:98 aidev smoke` (pass, exit 0, 19 checks), and independent delegated `cross` taskcheck (1 MUST fixed + re-verified).

## T4
- Saved prior snapshot `docs/migration/snapshots/before-20261212-host-api.json`.
- Updated `docs/migration/progress.json` (`T13.host-api` -> `accepted`, `source_revision: 8092e0840a5df39667f1294db5026a4970af66aa`) and regenerated `docs/migration/progress.md`.
- Verification: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check` (`OK 72.0% / full 50.0%`), `python3 -I scripts/tests/test_migration_progress.py` (12 tests OK).
