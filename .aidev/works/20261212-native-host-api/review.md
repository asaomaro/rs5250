# Review: 20261212-native-host-api

## タスク点検ログ
- T1 (delegated round 1, findings 3):
  - [must] `Registry::shutdown` で `self.idle.notified()` をロック前に `.enable()` せず lost-wakeup deadlock の恐れ — `crates/server/src/application/host/mod.rs:98-115` [conv:-] -> `tokio::pin!(notified); notified.as_mut().enable();` で修正済み。
  - [should] `HostCredentials.password` が早期リターン時に zeroize されず、`into_credentials` で二重コピー — `crates/server/src/application/host/ops.rs:34-69` [conv:-] -> `Drop` で `zeroize()` し、`self.password.take()` で直接 `Password::new` へ移譲するよう修正済み。
  - [should] `AttributesResponse` の `mfa` vs `job_name` の仕様表記差 — `design.md:50` [conv:-] -> `design.md` §3 を `{ server_version, server_level, password_level, mfa }` に整合済み。
