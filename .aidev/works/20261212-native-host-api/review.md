# Review: 20261212-native-host-api

## タスク点検ログ
- T1 (delegated round 1, findings 3):
  - [must] `Registry::shutdown` で `self.idle.notified()` をロック前に `.enable()` せず lost-wakeup deadlock の恐れ — `crates/server/src/application/host/mod.rs:98-115` [conv:-] -> `tokio::pin!(notified); notified.as_mut().enable();` で修正済み。
  - [should] `HostCredentials.password` が早期リターン時に zeroize されず、`into_credentials` で二重コピー — `crates/server/src/application/host/ops.rs:34-69` [conv:-] -> `Drop` で `zeroize()` し、`self.password.take()` で直接 `Password::new` へ移譲するよう修正済み。
  - [should] `AttributesResponse` の `mfa` vs `job_name` の仕様表記差 — `design.md:50` [conv:-] -> `design.md` §3 を `{ server_version, server_level, password_level, mfa }` に整合済み。
- cross (delegated round 1, findings 1):
  - [must] `ifs_read` と `spool_read` が `error.rs` を経由せず `502 HOST_ERROR` を固定返却し、`HostRefused`/`Timeout`/`Input` のステータス分類（AC4）が抜けていた — `crates/server/src/application/host/services.rs:1278-1477` [conv:-] -> `error.rs` に `From<&IfsFailure>` / `From<&PrintFailure>` を実装し、`services.rs` から委譲、`ifs_read` のテキスト変換エラー経路でも `ifs.close().await` を呼び、`host_api.rs` に `ifs/read` 拒否（422 + `host_return_code`）と `dtaq/receive` `wait_seconds: 31`（400）試験を追加して修正済み。

## 最終レビュー（独立・別コンテキスト）
- 判定: **APPROVED**（MUST: 0 / SHOULD: 0 / NIT: 2）
- 対象: `main..HEAD`（`crates/server/`、`docs/migration/`、`.aidev/works/20261212-native-host-api/`）
- 検証根拠: `cargo test -p ts5250-server -j 2 --offline --locked`（111 passed, 0 failed）、`DISPLAY=:98 aidev smoke`（19本 pass）、`migration-progress.py --check`（`OK 72.0% / full 50.0%`）、`test_migration_progress.py`（12 tests OK）
- 指摘:
  - [nit] `design.md` §3 の一部 DTO 略記と最終実装型の軽微な表記差 — `.aidev/works/20261212-native-host-api/design.md:52-63` [conv:-]
  - [nit] `ifs_list` の `IfsPageEnd::Missing(_)` 早期リターン時は `Drop` に委ねており明示 `ifs.close().await` を省略 — `crates/server/src/application/host/services.rs:1166-1176` [conv:-]
