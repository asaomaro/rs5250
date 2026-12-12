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
