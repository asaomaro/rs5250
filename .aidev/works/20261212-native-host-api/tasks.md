# Tasks: 20261212-native-host-api

## 方針・順序
T1（依存・信頼境界・ライフサイクル/取消・安全エラー・attributes/signon）、T2（残り12のホストサービスエンドポイント）、T3（全14エンドポイント・認可・TLS・取消・失敗/機密性のループバック結合試験と `cross` 点検）、T4（`aidev smoke`・独立点検確定後の `T13.host-api` 進捗台帳更新）の4タスクで直列に実装・検証・commit/pushする。

## 実装タスク
- [x] T1: `ts5250-hostserver` (`features = ["client"]`) 導入、`HostTrust::hostserver`、`settings::resolve_host_target`、`host::Registry`（並列上限・原子的 shutdown・`OperationPermit` ドロップ順序・`Api::drain`/`retire_grants`/`shutdown` 連携）、`host::error` 安全分類、`/api/host/{attributes,signon/verify}` を実装する（共有影響範囲: `settings.rs` の `HostTrust`、`application/mod.rs` の `drain`/`retire_grants`/`shutdown`）。
      対象: `crates/server/Cargo.toml`, `crates/server/src/application/mod.rs`, `crates/server/src/application/settings.rs`, `crates/server/src/application/host/mod.rs`, `crates/server/src/application/host/error.rs`, `crates/server/src/application/host/ops.rs`
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
- [ ] T2: 残り12の `/api/host/*` エンドポイント（CL コマンド、QGY 一覧4種、SQL クエリ、IFS 一覧/読取、スプール読取、データキュー属性/送信/受信）を `crates/server/src/application/host/` に実装する。
      対象: `crates/server/src/application/host/ops.rs`, `crates/server/src/application/host/mod.rs`, `crates/server/src/application/host/error.rs`
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
- [ ] T3: ループバック結合試験 `crates/server/tests/host_api.rs` を追加し、認可/スコープ/ロール（401/403/404/400/413）、`use_stored_credential` 規則、TLS（正常・未設定409・非信頼CA/ホスト名不一致の平文フォールバックなし）、ログアウト/取消・サーバー終了・クライアント切断時の取消とソケット閉鎖、タイムアウト/拒否/上限飽和（429）・機密非露出、全14エンドポイントの結合実行を検証し、`cargo test -p ts5250-server --offline --locked`・`DISPLAY=:98 aidev smoke`・独立 `cross` 点検を完了する。
      対象: `crates/server/tests/host_api.rs`
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [ ] T4: T1〜T3 の実装・結合検証（`cargo test -p ts5250-server` + `DISPLAY=:98 aidev smoke`）・独立点検（T1 taskcheck + `cross`）をコミット確定したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T13.host-api` のみを受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる（独立最終 `review` は `coding` 完了後に実施）。
      対象: `docs/migration/snapshots/before-20261212-host-api.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T3
      AC: AC6

## 変更と検証の対応
- T1: `cargo test -p ts5250-server --lib --offline --locked` + `cargo fmt -p ts5250-server -- --check` + T1 独立 `taskcheck`
- T2: `cargo test -p ts5250-server --lib --offline --locked` + `cargo fmt -p ts5250-server -- --check`
- T3: `cargo test -p ts5250-server --offline --locked` + `cargo fmt -p ts5250-server -- --check` + `DISPLAY=:98 aidev smoke` + T1〜T3 横断 `cross` 点検
- T4: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
