# Task Results: 20261212-native-host-api

## T1
- Added `ts5250-hostserver = { path = "../hostserver", features = ["client"] }` to `crates/server/Cargo.toml` `[dependencies]` (keeping `ts5250-hostserver` default/pure feature I/O-free).
- Added `HostTrust::hostserver` and `settings::resolve_host_target` in `crates/server/src/application/settings.rs`.
- Added `crates/server/src/application/host/{mod.rs,error.rs,ops.rs}` and integrated `host::Registry` into `Api` (`routes`, `drain`, `retire_grants`, `shutdown`).
- Verification: `cargo test -p ts5250-server --lib -j 2 --offline --locked` (50 passed, 0 failed) + `cargo fmt -p ts5250-server -- --check` + independent delegated T1 `taskcheck` (3 findings fixed).
