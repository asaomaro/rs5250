# Test Result — `20261212-native-host-ui-linux`

- **対象 HEAD**: `236f067b2c67f819da6283870153e265ca342caf`
- **実行環境**: Linux x86_64、専用 Xvfb `:98`（`1280x800x24`）、実 WebKitGTK 4.1、Node なし `PATH=/no-node-runtime`
- **実行結果**:
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts`: exit 0（公式 `vue-tsc` 0 errors + Vite 285 modules）
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/native-host-api.test.ts ui/test/native-api.test.ts ui/test/native-auth.test.ts`: 19 pass, 0 fail (95 assertions)
  - `DISPLAY=:98 /usr/bin/python3 scripts/host-ui-webview-smoke.py`: exit 0 (`{"ok": true, "webview": "webkit2gtk-4.1", "display": ":98", "node_free_server": true, "panes_verified": ["HostListPane", "SqlPane", "IfsPane", "SpoolPane", "CommandPane"], "tls_fail_closed_409": true, "logout_cleanup": true, "legacy_url_hits": 0}`)
  - `DISPLAY=:98 aidev smoke`: exit 0 (`smoke: pass (exit 0, 19 本)`)
- **既存 Vue 比較**: `task-results.md` に再利用維持・変更（`HostCredentialBar.vue`・直接 CL コマンド欄）・明示抑止・未確認範囲を記録済み。
- **未確認範囲**: 通常配信先 `web/` 切替、外観ピクセル比較、Windows x86_64 環境、実 IBM i 実機接続は未確認。
- **移行進捗への影響**: `T13.host-ui-linux`（`weight: 1/28`）を受入済みへ更新（`73.0% → 73.3%`）。
