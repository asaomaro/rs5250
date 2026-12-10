# テスト結果: 20261210-native-vue-multiprotocol-printer

## 対象
- ブランチ: `feature/native-vue-multiprotocol-printer`
- 対象 HEAD: `90cb7d6`（Rust `crates/`・通常配信先 `web/`・進捗台帳 `docs/migration/progress.json` は未変更）
- 変更範囲: `ui/src/{native/,stores/,components/,composables/,session-controller.ts}`, `ui/test/`, `ui/provenance.json`, `scripts/native-vue-client-smoke.py`, `README.md`, `ui/README.md`

## 実行結果
1. 公式 Vue 型検査 + Node なし Vite ビルド:
   - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts`
   - 結果: exit 0（`ui/typecheck.ts` 通過、280 modules built、`ui/dist` 生成）
2. Vue 単体・契約・provenance テスト:
   - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/`
   - 結果: exit 0（44 pass / 0 fail / 1103 expect、11 ファイル）
   - 確認範囲: TN3270/VT/5250 プリンター設定 CRUD・`kind` 変更拒否・未結線設定抑止（`native-systems.test.ts`）、TN3270 `screenFor3270`・VT `vtFrameForVue` の非表示セル秘匿・色・幅2・wrap（`native-frame.test.ts`）、VT `input_version`/`version` 区別・409 非切断（`native-terminal-client.test.ts`）、5250 プリンターの 1 タブ 1 ハンドル所有・409 非再送・閉鎖後遅延応答無視（`native-printer-client.test.ts`）、`provenance.json` SHA-256 照合・原典 CSS/フォント保持・Node builtin 不在（`native-provenance.test.ts`）
3. 実 HTTP 合成対向（4 系統一括）:
   - `python3 scripts/native-vue-client-smoke.py --server target/debug/ts5250-server --bun /tmp/rs5250-vue-research/bun-linux-x64/bun`
   - 結果: exit 0（Node 無し PATH）
   - 出力: `{"vue_stores_native_http": true, "native_settings_crud": true, "saved_selection": true, "typed_draft_single_aid": true, "tn3270_projection_edit_aid": true, "vt_projection_input_resize": true, "printer_scs_preview_file_eoj": true, "disconnect": true, "logout_clears_content_and_scopes": true, "synthetic_only": true, "node_absent": true}`
4. Linux 実 WebView（WebKitGTK + 専用 Xvfb、既存 5250 回帰）:
   - `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop --web-root ui/dist --account-server target/debug/ts5250-server --vue --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`
   - 結果: exit 0（全 11 項目 `true`、`original_vue: true`, `node_tools_removed_from_path: true`。確認範囲はサインイン・設定作成・5250 表示/入力/AID・切断・ログアウトの既存 5250 回帰であり、TN3270・VT・5250 プリンターの DOM 結合は含まない）
5. 全体 smoke（専用 Xvfb `DISPLAY=:98`）:
   - `DISPLAY=:98 aidev smoke`
   - 結果: `smoke: pass (exit 0, 19 本)`
   - 内訳: `migration-progress.py --check` (`OK 66.7% / full 50.0%`), `native-smoke.py`, `native-authority-smoke.py`, `native-multiprotocol-live.py --self-check`, `pcml_native`, `hostserver_program_probe` + 34 tests, `hostserver_database_probe` + 11 + 15 tests, `display_session_probe` + 4 tests, `tn3270_session_probe` + 7 tests, `vt_session_probe` + 5 tests, `printer_session_probe`, `replay_session_probe`, `scs-html-native.py` (4 cases OK)
6. 移行進捗台帳の整合性:
   - `python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
   - 結果: `OK 66.7% / full 50.0%` / 12 tests OK
   - 本 work による受入経路の変更・加点なし（通常配信先 `web/` 未切替および未検証項目残存のため）

## 未検証の穴（明示）
- TN3270・VT・5250 プリンターの Linux 実 WebView DOM 結合（`scripts/terminal-webview-smoke.py --vue` は既存 5250 回帰のみ。3 系統は `scripts/native-vue-client-smoke.py` による実 HTTP 合成対向＋Bun ストア結合で確認済み）
- Windows（WebView2）での `ui/dist` 起動・操作・外観比較
- 実機 IBM i（5250 / TN3270 / VT / 5250 プリンター）対向での実測
- OS IME 変換・確定入力
- HPT（Host Print Transform）の WebView 実画面操作と自動 PDF/実印刷
- 既存通常配信先 `web/` の切替（利用者承認待ち）
