# タスク: 関連プリンター失敗・期限切れ時の ACS 準拠表示起動と通知

## 方針・順序
Rust サーバーの関連付け失敗・期限切れフォールバックと統合試験（T1）、通常配信画面通知・Linux 実 WebView 結合検証（T2）、T1・T2 横断の `cross` 点検後の進捗台帳 `T10.association-failure-linux` 更新（T3）の 3 タスクで直列に実装・検証・commit/push する。状態遷移・資源所有を変更する T1 は個別 taskcheck を実施し、T2 完了後に T1・T2 横断の `cross`、最後に T3 を含む独立最終 `review` を行う。

## 実装タスク
- [ ] T1: `crates/server/src/terminal/registry/{mod.rs,runner.rs}` と `crates/server/src/application/terminals.rs` に `AssociationIssue::{Failed, Timeout}`・`PrinterAssociation::Unavailable(AssociationIssue)`・`run_associated` の失敗/期限切れフォールバック（プリンター回収・`IBMASSOCPRT` なしで 5250 表示起動・`stopping`/`unclaimed` は非起動で `Closed`・`/printer` へ `reason` 返却）を実装し、`crates/server/tests/server.rs` で無名応答・接続拒否・attach 失敗・期限切れ・表示側失敗区別・待ち中 `DELETE` を検証する。
      対象: `crates/server/src/terminal/registry/mod.rs`, `crates/server/src/terminal/registry/runner.rs`, `crates/server/src/application/terminals.rs`, `crates/server/tests/server.rs`
      依存: なし
      AC: AC1, AC2, AC4
- [ ] T2: `web/assets/terminal.js` で `/printer` の `reason`（`failed` / `timeout`）受信時に「関連帳票」ボタン非表示のまま `#terminal-status` へ通知して表示端末入力を継続させ、`crates/desktop/src/main.rs` の `--smoke-test` 専用 `association-ui` へ `notice` を追加し、`scripts/terminal-webview-smoke.py` に `--associated-failure` を追加して Linux 実 WebView（WebKitGTK + 専用 Xvfb、Node 無し PATH）で失敗・期限切れの両方を 2 回連続検証し、既存 `--associated-printer` 成功経路の無退行も確認する。
      対象: `web/assets/terminal.js`, `crates/desktop/src/main.rs`, `scripts/terminal-webview-smoke.py`
      依存: T1
      AC: AC3, AC4
- [ ] T3: T1・T2 の実装・検証・独立 `cross` 点検をコミット確定したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T10.association-failure-linux` のみを受入済みへ更新し、`migration-progress.py --write` / `--check`・`test_migration_progress.py`・`DISPLAY=:98 aidev smoke` の通過を確認する（`T10.association-failure-windows` や他未検証経路は未変更）。
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/before-20261212-association-failure-linux.json`
      依存: T2
      AC: AC4, AC5

## 変更と検証の対応
- T1: `cargo test -p ts5250-server --offline --locked` + `cargo fmt -p ts5250-server -- --check` + T1 独立 taskcheck
- T2: `cargo build -p ts5250-server -p ts5250-desktop -j 2 --offline --locked` + `python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop --web-root web --account-server target/debug/ts5250-server --associated-failure --xvfb <Xvfb>`（内部で Node 無し PATH・2 回連続）+ 同 `--associated-printer`（成功経路回帰）+ `cargo fmt -p ts5250-desktop -- --check` + T1・T2 横断 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` + `DISPLAY=:98 aidev smoke`
