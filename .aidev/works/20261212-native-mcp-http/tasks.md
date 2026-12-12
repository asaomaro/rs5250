# Tasks: 20261212-native-mcp-http

## 方針・順序
T1（MCP JSON-RPC 2.0 プロトコル層・`POST /api/mcp`・既存 `settings`/`terminals`/`host` へのインプロセス委譲・T1 独立 taskcheck）、T2（全13ツール・Bearer/Cookie/Origin/JSON-RPC エラー・5250 端末操作・ホストサービス・TLS・Bearer 取消/サーバー終了取消のループバック結合試験 `crates/server/tests/mcp_http.rs` + `cargo test -p ts5250-server` + `aidev smoke` + `cross` 点検）、T3（前回スナップショット保存と `T13.mcp-http` 進捗台帳更新）の3タスクで直列に実装・検証・commit/pushする。

## 実装タスク
- [x] T1: `crates/server/src/application/mcp/{protocol.rs,mod.rs}` を新設し、`application/{mod.rs,access.rs,settings.rs,terminals.rs,host/mod.rs}` に最小の `pub(super)` 委譲口を追加して `POST /api/mcp`（ライフサイクル + 全13ツール、厳密な `Content-Type`・`id: null`/バッチ拒否・`Api::publish`/`publish_for`・`DispatchOutcome::Revoked` -> HTTP 401）を実装する（共有影響範囲: `application/mod.rs` のルーティング、`access.rs`/`settings.rs`/`terminals.rs`/`host/mod.rs` の可視性・委譲口）。
      対象: `crates/server/src/application/mcp/protocol.rs`, `crates/server/src/application/mcp/mod.rs`, `crates/server/src/application/mod.rs`, `crates/server/src/application/access.rs`, `crates/server/src/application/settings.rs`, `crates/server/src/application/terminals.rs`, `crates/server/src/application/host/mod.rs`
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
- [ ] T2: ループバック結合試験 `crates/server/tests/mcp_http.rs` を追加し、認可/Bearer/Cookie/Origin/`Content-Type`/メソッド/サイズ拒否（400/401/403/405/413）、JSON-RPC エラー（-32700/-32600/-32601/-32602・バッチ・`id: null`）、MCP ライフサイクル、5250 端末一連操作（秘匿欄マスク含む）、ホストサービス7ツール、スコープ/ロール隔離、TLS 未設定409、Bearer トークン取消およびサーバー終了時の即時取消、機密非露出を検証し、`cargo test -p ts5250-server --offline --locked`・`aidev smoke`（X11/Xvfb `DISPLAY`）・独立 `cross` 点検を完了する。
      対象: `crates/server/tests/mcp_http.rs`
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [ ] T3: T1〜T2 の実装・結合検証（`cargo test -p ts5250-server` + `aidev smoke`）・独立点検（T1 taskcheck + `cross`）をコミット確定したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T13.mcp-http` のみを受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる（独立最終 `review` は `coding` 完了後に実施）。
      対象: `docs/migration/snapshots/before-20261212-mcp-http.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T2
      AC: AC6

## 変更と検証の対応
- T1: `cargo test -p ts5250-server --lib --offline --locked` + `cargo fmt -p ts5250-server -- --check` + T1 独立 `taskcheck`
- T2: `cargo test -p ts5250-server --offline --locked` + `cargo fmt -p ts5250-server -- --check` + `DISPLAY=:98 aidev smoke` + T1〜T2 横断 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
