# テスト結果: 20261210-native-vue-webview-hpt

## 対象
- ブランチ: `feature/native-vue-webview-hpt`
- 対象 HEAD: `1729726`（進捗台帳 `source_revision`: `e2ad86c66d617f584bc81436e4ab9bbeb975d5aa`）
- 変更範囲: `crates/desktop/src/main.rs`（`--smoke-test` probe の `downloadPath` 出力追加のみ）, `scripts/terminal-webview-smoke.py`, `scripts/native-vue-client-smoke.py`, `ui/test/native-session-live.ts`, `docs/migration/{progress.json,progress.md,snapshots/before-20261211-printer-hpt-linux.json}`
- 未変更: `web/`（製品配信画面は HPT 実装済みのため無変更）、`ui/src/`、`crates/server/`、`AGENTS.md`、`.aidev/requests/20261205-web-reuse-audit.md`

## 実行結果
1. Linux 実 WebView HPT 検証（WebKitGTK + 専用 Xvfb、Node 無し PATH、2 回連続）:
   - `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop --web-root web --account-server target/debug/ts5250-server --printer --printer-hpt --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`
   - 結果: exit 0（2 回連続全項目 `true`、`fixture_filename: "ts5250-report-1.prn"`、`HPT_PAYLOAD_1` 完全一致、非プレビュー、ダウンロード時 EOJ 判断応答未送信、`written`・`cancel` 応答送信、`#terminal-close` 後 DOM 消去 `jobs == 0 && downloadPath == ''` および実ハンドル認証済み `/file` HTTP `404`、ログアウト後未認証 HTTP `401`）
2. Linux 実 WebView SCS 回帰（2 回連続）:
   - 同 `--printer --printer-download-only`
   - 結果: exit 0（2 回連続成功、`fixture_filename: "ts5250-report-1.html"`）
3. 再利用 Vue 実 HTTP 5 系統検証（Node 無し PATH）:
   - `python3 scripts/native-vue-client-smoke.py --server target/debug/ts5250-server --bun /tmp/rs5250-vue-research/bun-linux-x64/bun`
   - 結果: exit 0（全 12 項目 `true`、`printer_hpt_file_cancel_eoj: true`、固定 `PrinterReply::NoError` 照合含む）
4. 再利用 Vue 単体・契約・provenance テスト:
   - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/`
   - 結果: exit 0（44 pass / 0 fail / 1103 expect）
5. Rust フォーマット検査:
   - `cargo fmt -p ts5250-desktop -- --check`
   - 結果: exit 0
6. 進捗台帳の生成・検査・回帰テスト:
   - `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
   - 結果: `OK 66.9% / full 50.0%`（`T13.printer-hpt-linux` +1/56 のみ受入済みへ更新、前回スナップショット `docs/migration/snapshots/before-20261211-printer-hpt-linux.json` 保存）、12 tests OK
7. 全体 smoke（専用 Xvfb `DISPLAY=:98`）:
   - `DISPLAY=:98 aidev smoke`
   - 結果: `smoke: pass (exit 0, 19 本)`

## 未検証の穴（明示）
- Windows（WebView2）での HPT 実 WebView 検証（`T13.printer-hpt-windows` は `remaining` のまま保持）
- 実機 IBM i の HPT（`*HP4` 等）プリンター対向
- 自動 PDF 出力・OS 指定プリンター自動出力（`T13.auto-pdf-*`, `T13.auto-print-*`）
- 再利用 Vue（`ui/dist`）の Linux 実 WebView DOM での HPT 操作（再利用 Vue の HPT は `scripts/native-vue-client-smoke.py` の実 HTTP ストア結合で検証済み）
- 通常配信先 `web/` の `ui/dist` への切替
