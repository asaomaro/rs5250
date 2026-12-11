# テスト結果: 20261211-native-association-failure

## 対象
- ブランチ: `feature/native-association-failure`
- 対象 HEAD: `919c3d4`（進捗台帳 `source_revision`: `0b03725f959d2c7f90f5fbdbc6aea0a311a56173`）
- 変更範囲: `crates/server/src/terminal/registry/{mod.rs,runner.rs}`, `crates/server/src/application/terminals.rs`, `crates/server/tests/server.rs`, `web/assets/terminal.js`, `crates/desktop/src/main.rs`（`--smoke-test` 専用 probe のみ）, `scripts/terminal-webview-smoke.py`, `docs/migration/{progress.json,progress.md,snapshots/before-20261212-association-failure-linux.json}`
- 未変更: `ui/`、`AGENTS.md`、`.aidev/requests/20261205-web-reuse-audit.md`

## 実行結果
1. Rust サーバー全テスト・フォーマット:
   - `cargo fmt -p ts5250-server -p ts5250-desktop -- --check`: exit 0
   - `cargo test -p ts5250-server -j 2 --offline --locked`: 104 passed（50 unit + 2 `account_init` + 52 integration、0 failed、0 warnings）
   - 検証範囲: 無名応答・プリンター TLS 失敗・接続拒否・容量到達 `attach` 失敗・10 秒 `ASSOCIATED_DEVICE_WAIT` 期限切れでのプリンター回収＋`IBMASSOCPRT` 不在＋5250 表示起動＋`/printer` `reason` 返却、待ち中 `DELETE` 非起動回収、表示側独自失敗の区別、成功経路・手動プリンター所有権保護
2. Linux 実 WebView 関連プリンター失敗・期限切れ結合（WebKitGTK + 専用 Xvfb、Node 無し PATH、2 回連続）:
   - `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop --web-root web --account-server target/debug/ts5250-server --associated-failure --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`
   - 結果: exit 0（2 回連続全項目 `true`、`associated_failed_fallback_display_and_notice: true`, `associated_timeout_fallback_display_and_notice: true`, `no_ibmassocprt_wire: true`, `keyboard_aid_and_disconnect: true`）
3. Linux 実 WebView 関連プリンター成功経路回帰（2 回連続）:
   - 同 `--associated-printer`
   - 結果: exit 0（2 回連続全項目 `true`）
4. 進捗台帳の生成・検査・回帰テスト:
   - `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
   - 結果: `OK 67.9% / full 50.0%`（`T10.association-failure-linux` +1/12 のみ受入済みへ更新、前回スナップショット `docs/migration/snapshots/before-20261212-association-failure-linux.json` 保存）、12 tests OK
5. 全体 smoke（専用 Xvfb `DISPLAY=:98`）:
   - `DISPLAY=:98 aidev smoke`
   - 結果: `smoke: pass (exit 0, 19 本)`

## 未検証の穴（明示）
- Windows（WebView2）での関連プリンター失敗・期限切れ実 WebView 検証（`T10.association-failure-windows` は `remaining` のまま保持）
- 実機 IBM i での関連プリンター失敗・期限切れ測定
- 再利用 Vue（`ui/`）への関連プリンター UI 結線（本 work 対象外）
- 通常配信先 `web/` の `ui/dist` への切替
