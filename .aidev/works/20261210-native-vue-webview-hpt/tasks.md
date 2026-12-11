# タスク: Linux 実 WebView HPT 結合検証と再利用 Vue HPT 検証

## 方針・順序
Linux 実 WebView の HPT 検証（T1）、再利用 Vue の実 HTTP HPT 検証（T2）、進捗台帳同期と回帰確認（T3）の 3 タスクで直列に実装・検証・commit/push する。12月4日規約に従い、試験・検証スクリプトと台帳更新が中心の本 work では、T1・T2 完了後の横断 `cross` と最終独立 `review` で点検を行う（製品コードの権限・状態遷移を変更する場合はそのタスクで taskcheck を実施する）。

## 実装タスク
- [x] T1: `scripts/terminal-webview-smoke.py` に `--printer-hpt`（`configure_accounts` の `transform_to: "*HP4"`、`printer_hpt_host`、`verify_printer_hpt`）を追加し、Linux 実 WebView（WebKitGTK + 専用 Xvfb、Node 無し PATH）で非プレビュー・`ts5250-report-1.prn` バイト一致・ダウンロード時 EOJ 判断応答未送信・明示 `written`/`cancel`・切断後 `/file` 404 とログアウト失効を 2 回連続検証し、既存 SCS `--printer --printer-download-only` の無退行も確認する。
      対象: `scripts/terminal-webview-smoke.py`
      依存: なし
      AC: AC1, AC2, AC4
- [x] T2: `scripts/native-vue-client-smoke.py` と `ui/test/native-session-live.ts` に HPT 合成対向（5 系統目）を追加し、再利用 Vue ストア経由で `host_transformed`・`/preview` 404・`/file` 不透明バイト一致・明示 `cancel` 判断・ログアウト回収を Node 無し PATH で検証する。
      対象: `scripts/native-vue-client-smoke.py`, `ui/test/native-session-live.ts`
      依存: T1
      AC: AC3, AC4
- [ ] T3: `docs/migration/policy.md` に従い前回スナップショットを保存したうえで `docs/migration/progress.json` の `T13.printer-hpt-linux` を受入済みへ更新し、`migration-progress.py --write` / `--check`・`test_migration_progress.py`・`aidev smoke`・Vue 44 本テストの通過を確認する（`T13.printer-hpt-windows` や未検証項目は未変更）。
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/`
      依存: T2
      AC: AC4, AC5

## 変更と検証の対応
- T1: `python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop --web-root web --account-server target/debug/ts5250-server --printer --printer-hpt --xvfb <Xvfb>`（内部で Node 無し PATH を構成し 2 回連続実行）+ 同 `--printer --printer-download-only`（SCS 回帰）
- T2: `python3 scripts/native-vue-client-smoke.py --server target/debug/ts5250-server --bun <Bun>`（内部で `PATH=/no-node-runtime` を構成）+ `PATH=/no-node-runtime <Bun> test ui/test/`
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` + `DISPLAY=:98 aidev smoke` + `PATH=/no-node-runtime <Bun> test ui/test/`
