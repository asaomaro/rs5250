# Task Results — `20261212-native-customization-linux`

## T1: 外観・マクロ・ネイティブ TN5250 マクロ再生 API と結合試験
- **変更ファイル**: `crates/server/src/settings/store.rs`, `crates/server/src/application/mod.rs`, `crates/server/src/application/settings.rs`, `crates/server/src/application/macros.rs`, `crates/server/src/terminal/mod.rs`, `crates/server/src/terminal/input.rs`, `crates/server/src/application/terminals.rs`, `crates/server/tests/customization.rs`
- **検証**:
  - `cargo fmt -p ts5250-server -- --check`: exit 0
  - `cargo test -j 2 -p ts5250-server --test customization --offline --locked`: 3 passed, 0 failed（外観スコープ分離・範囲検証・省略時保全・再起動永続化、マクロ CRUD・暗号化保存・平文非露出・所有者分離・鍵なし 409 `MISSING_KEY` fail-closed、合成 TN5250 対向への `macro-step` サーバー内復号差し込みと未認証/他ユーザー/不存在/重複範囲拒否）
  - 独立 T1 `taskcheck`（`952e4c5b-3aa6-45f7-8fbb-b35e5f322b11`）: `VERDICT: PASS` (`MUST: 0 / SHOULD: 1 / NIT: 3`)、SHOULD-1（`SecretFieldValue` の `Drop` 時 `zeroize`）も即時反映・再テスト済み
- **進捗台帳への影響**: UI 結線・Linux 実 WebView 検証未完了のため `docs/migration/progress.json` 未変更。

## T2: 既存 Vue UI 結線・Bun 試験・実 Linux WebKitGTK 4.1 結合試験・`cross` 点検
- **変更ファイル**: `ui/src/composables/useTheme.ts`, `ui/src/stores/macros.ts`, `ui/src/native/api.ts`, `ui/src/native/draft.ts`, `ui/src/native/terminal-client.ts`, `ui/src/session-controller.ts`, `ui/provenance.json`, `ui/test/native-customization.test.ts`, `scripts/customization-webview-smoke.py`
- **検証**:
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts`: exit 0（公式 `vue-tsc` 0 エラー + Vite 285 モジュールビルド）
  - `/tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/`: 53 pass, 0 fail（`native-customization.test.ts`・`native-provenance.test.ts` 含む 1156 assertions）
  - `DISPLAY=:98 /usr/bin/python3 scripts/customization-webview-smoke.py`: `{"ok": true, "appearance_restart_persisted": true, "keybindings_reload_persisted": true, "macro_recorded_encrypted_no_disk_leak": true, "macro_reload_rename_play_keybind_delete": true, "host_records_verified": 3, "nodefree_server": true}`
  - `DISPLAY=:98 aidev smoke`: `smoke: pass (exit 0, 19 本)`
  - 独立 `cross` 点検（`14de4d57-8acd-4ae9-9d5b-9c38227a1860`）: `VERDICT: PASS` (`MUST: 0 / SHOULD: 0 / NIT: 1`)
- **進捗台帳への影響**: 独立最終 `review` 後に T3 で更新する。

## T3: 独立最終レビュー完了・移行進捗台帳の更新 (`T13.customization-linux`)
- **変更ファイル**: `docs/migration/snapshots/before-20261212-customization-linux.json`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261212-native-customization-linux/{test-result.md,review.md,tasks.md,task-results.md}`
- **検証**:
  - 独立最終レビュー（`2221a1dc-e043-46fa-920d-c4fbff3021c1`）: `VERDICT: APPROVED` (`MUST: 0 / SHOULD: 0 / NIT: 1`)
  - `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`: pass (`T13.customization-linux` 受入済みへ更新)
