# Test Result — `20261212-native-customization-linux`

- **対象 HEAD**: `d25abe1` (`feature/native-customization-linux`, T1 `0c80669` + T2 `d25abe1`)
- **対象経路**: `T13.customization-linux`（`linux x86_64`, 重み `1/28`）
- **実行環境**: Linux x86_64（`PATH=/no-node-runtime` Node 非依存ビルド・サーバー起動、実 Linux WebKitGTK 4.1 on Xvfb `DISPLAY=:98`）

## 検証結果
1. `cargo fmt -p ts5250-server -- --check`: exit 0
2. `cargo test -j 2 -p ts5250-server --offline --locked`: exit 0（139 passed, 0 failed）
   - `tests/customization.rs`（3 本）:
     - `appearance_api_enforces_scope_validation_and_restart_persistence`: ローカル・認証（admin/user 分離）・未認証 401・`font_points` 省略時保全・範囲外 400・サーバー再起動後永続化を確認
     - `macros_api_crud_encryption_secrecy_isolation_and_no_key_fail_closed`: 鍵あり暗号化保存・`personal-state.json` と API 応答の平文秘密非露出・所有者分離（他ユーザー 404）・改名・再起動永続化・削除・鍵なし 409 `MISSING_KEY` fail-closed を確認
     - `macro_step_resolves_server_secrets_into_tn5250_and_rejects_unauthorized`: 合成 TN5250 対向への通常欄＋サーバー復号秘密欄＋`Enter` (`0xF1`) 送信と、未認証 401・他ユーザー端末 403/404・不存在マクロ 404・重複 `start` 400 の拒否を確認
3. `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts`: exit 0（公式 `vue-tsc` 0 エラー + Vite 285 モジュールビルド）
4. `/tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/`: exit 0（53 pass, 0 fail, 1156 assertions）
   - `ui/test/native-customization.test.ts`（3 本）: `macrosStore` の `authStore.identity` 変化時同期クリア、`keybindingsStore` の `macro:<id>` 割当・解決・削除、`macro-engine` / `sendKeyWithFields` の `readOnly`・`mismatch` 拒否を確認
   - `ui/test/native-provenance.test.ts`: 全追跡ソースの SHA-256 一致・Node 組み込み非混入を確認
5. `DISPLAY=:98 /usr/bin/python3 scripts/customization-webview-smoke.py`: exit 0
   - `{"ok": true, "appearance_restart_persisted": true, "keybindings_reload_persisted": true, "macro_recorded_encrypted_no_disk_leak": true, "macro_reload_rename_play_keybind_delete": true, "host_records_verified": 3, "nodefree_server": true}`
   - 無改造の `ts5250-server`（Node 非依存 PATH）+ 無改造 `ui/dist/` + 実 Linux WebKitGTK 4.1 ウィンドウ上で、`DesignMenu.vue`（ダーク・スキン・タブシステム名 + サーバー再起動後保持）、`KeybindingsPanel.vue`（`ctrl+shift+k` 追加・リロード保持 + `macro:<id>` 割当と発火）、`MacroMenu.vue`（通常欄＋非表示パスワード欄の記録・暗号化保存・ディスク/API 平文非露出・リロード保持・改名・再生・削除、合成ホスト 3 レコード往復）を確認
6. `DISPLAY=:98 aidev smoke`: `smoke: pass (exit 0, 19 本)`

## 既存 Vue との比較・意図的差分および未検証範囲
- **既存 Vue との再利用・差分**: `DesignMenu.vue`・`KeybindingsPanel.vue`・`MacroMenu.vue`・`macro-{record,engine}.ts`・`stores/{appearance,keybindings}.ts` は無改造再利用。Rust `SettingsStore::save_macro` は全マクロを AEAD 暗号化保存するため、`TS5250_STATE_KEY` 未設定時は `canStoreSecrets: false` かつ保存は `409 MISSING_KEY` fail-closed（旧 Node 版の鍵なし平文マクロ保存は意図的に持たない）。
- **未検証・対象外範囲**: Windows 環境（`T13.customization-windows`）、実 IBM i ホスト接続・OS IME 入力、通常配信先 `web/` の切替。
