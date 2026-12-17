# タスク結果記録: 20261217-native-vue-unification

## T1: 起動確認・既定配信先・Rust サーバー契約試験を `ui/dist` へ切替
- 変更ファイル:
  - `scripts/native-smoke.py`（既定 `ui/dist`、`id="app"`、`vue-ready`）
  - `scripts/windows-smoke.ps1` / `scripts/windows-smoke-checks.ps1`（既定 `ui\dist`、`id="app"`、`vue-ready`）
  - `scripts/native-authority-smoke.py`, `scripts/native-multiprotocol-live.py`（`--web-root ui/dist`）
  - `scripts/native-lifecycle-linux.py`, `scripts/native-resource-benchmark-linux.py`（既定 `ui/dist`、`vue-ready` + `vue-ui`）
  - `crates/server/tests/server.rs`（`built_vue_shaped_static_assets_are_served_with_healthz` へ置換し `../../web` 依存を除去）
- 検証結果:
  - `cargo test -p ts5250-server --test server built_vue_shaped_static_assets_are_served_with_healthz --offline --locked` — PASS (`1 passed`)
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts` — PASS (`285 modules transformed`, `ui/dist` 生成)
  - `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts\windows-smoke-checks.ps1` — PASS (`{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}`)
  - `env -u WAYLAND_DISPLAY DISPLAY=:98 GDK_BACKEND=x11 aidev smoke` — PASS (`smoke: pass (exit 0, 19 本)`、`native-smoke.py` 5 シナリオ・`native-authority-smoke.py`・`native-multiprotocol-live.py --self-check`・`scs-html-native.py` 4 ケース全通過)

## T2: 既存 Vue の 3 ギャップ結線と provenance 更新
- 変更ファイル:
  - `ui/src/native/{api.ts,printer-client.ts,settings.ts,screen.ts,vue-session.ts}`
  - `ui/src/stores/{systems.ts,sessions.ts}`, `ui/src/session-controller.ts`
  - `ui/src/components/{EmulatorPane.vue,ScreenGrid.vue,PrinterPane.vue}`
  - `ui/test/native-unification-gaps.test.ts`, `ui/provenance.json`
- 検証結果:
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts` — PASS (`285 modules transformed`)
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/` — PASS (`57 pass / 0 fail / 1172 expect`, `native-provenance.test.ts` 含む)
  - `python3 scripts/native-vue-client-smoke.py --server target/debug/ts5250-server --bun /tmp/rs5250-vue-research/bun-linux-x64/bun` — PASS (全 12 項目 `true`, `node_absent: true`)
  - Linux WebView 5250 回帰 (`terminal-webview-smoke.py --vue --web-root ui/dist`) — PASS (全 11 項目 `true`)
  - 独立 taskcheck (R1: 3 findings 修正、R2: 2 findings 修正)

## T3: Linux 実 WebView 全シナリオ・寿命/資源再計測（`ui/dist`）
- 変更ファイル:
  - `crates/server/src/settings/model.rs`, `crates/server/src/application/settings.rs`（保存 5250 セッションの `display_options.enhanced` 対応）
  - `ui/src/native/settings.ts`, `ui/src/stores/systems.ts`, `ui/test/native-systems.test.ts`, `ui/provenance.json`（`enhanced` 双方向マッピング）
  - `scripts/vue-webview-smoke.py`（Linux WebKitGTK 4.1 / Windows Edge WebView2 CDP 共通の Vue 実 WebView 全 9 シナリオ試験）
- 設計メモ: `customization-webview-smoke.py` と同一の無改変 `ts5250-server` + `ui/dist` 実 WebView 方式を採用したため、`crates/desktop/src/main.rs` へ新規テスト専用 probe を増設せず安全境界を維持した。
- 検証結果:
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/` — PASS (`57 pass / 0 fail / 1172 expect`)
  - `env -u WAYLAND_DISPLAY DISPLAY=:98 GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 /usr/bin/python3 scripts/vue-webview-smoke.py` — PASS (`5250_keyboard`, `5250_extended`, `tn3270`, `vt_keys_paste_resize`, `printer_scs_preview_download_print_eoj`, `printer_hpt_nonpreview_download_eoj`, `associated_printer_switch_return_close`, `associated_printer_failure_fallback_notice`, `logout_revokes_access` 全 `true`, `node_free_server: true`)
  - `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/native-lifecycle-linux.py --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb --rounds 1` — PASS (`ui/dist`, `no_node_path: true`, 全 5 項目 `true`)
  - `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/native-resource-benchmark-linux.py --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb --idle-rounds 1 --active-rounds 1 --long-run-cycles 2` — PASS (`ui/dist`, `no_node_path: true`, `residual_processes: 0`, `all_peers_eof: true`, idle max RSS 416 MB / PSS 255 MB, active max RSS 419 MB / PSS 259 MB, long_run max settle RSS 422 MB / PSS 261 MB)

## T4: Windows 実 WebView2 / Edge CDP（`ui/dist`）での Vue 全シナリオ・起動確認の再取得
- 変更ファイル:
  - `scripts/vue-webview-smoke.py`（Enter 後の `.busy-overlay` 解除待機、および `.grid-row` 実測矩形からのポインター座標算出で OS/DPI 非依存化）
- 検証結果:
  - Windows MSVC ビルド: `cargo.exe build -j 4 -p ts5250-server -p ts5250-desktop --offline --locked --target-dir "$env:TEMP\rs5250-win-target"` — PASS
  - Windows 起動 smoke (`ui\dist`): `scripts\windows-smoke.ps1 -BinaryRoot "$env:TEMP\rs5250-win-target\debug"` — PASS (`standalone`, `native-close`, `window-close`, `early-close`, `missing-assets` 全 5 シナリオ `no_node_path: true`, `vue-ready`)
  - Windows 実 WebView2 / Edge CDP 全 9 シナリオ: `C:\Windows\py.exe -3 -I scripts\vue-webview-smoke.py --server "$env:TEMP\rs5250-win-target\debug\ts5250-server.exe"` — PASS (`edge-cdp`, `reused-vue-dist`, `node_free_server: true`, 全 9 シナリオ `true`)
  - Linux WebKitGTK 4.1 同一スクリプト再確認 — PASS

## T5: 進捗台帳の Vue 証拠差替えと規約・参照文書の `ui/dist` 化
- 変更ファイル:
  - `docs/migration/snapshots/before-20261217-vue-unification.json`（差替え前スナップショット保存）
  - `docs/migration/{progress.json,progress.md}`（20 経路の `web/` 実装・注記を既存 Vue `ui/src/...` および `scripts/vue-webview-smoke.py` / 本 work 証跡へ差替え、受入取消 0 件、`web/` 参照 0 件）
  - `AGENTS.md`（起動確認記述の `ui/dist` 化。冒頭の 2026-12-05 未コミット監査依頼は保持）, `README.md`, `ui/README.md`, `docs/reference/{api-contract-coverage,native-settings-state,native-application-authority,windows-native-verification,native-resource-operations-linux}.md`
- 検証結果:
  - `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` — PASS (`OK 96.9% / full 78.6%`, `12 tests OK`, 受入取消 0 件)
  - `progress.json` / `progress.md` の `web/` 参照検査 — 0 件

## T6: `web/` および `#foundation` 専用コードの削除と削除後再検証
- 変更ファイル:
  - `web/` 配下 7 ファイル削除（`web/index.html`, `web/assets/{app.css,app.js,printer.js,terminal-screen.js,terminal.css,terminal.js}`）
  - `crates/desktop/src/main.rs`（`#foundation` 専用 DOM_PROBE・title ハンドラ 171 行削除、`vue-ready`/`vue-ui`/`status-visible`/`webview-timeout` を保持）
  - `scripts/terminal-webview-smoke.py`（`--web-root` 既定 `ui/dist`、`main()` を Vue 専用へ整理し `#foundation` 専用 CLI フラグを除去）
  - `scripts/migration-progress.py`, `scripts/tests/test_migration_progress.py`（過去スナップショットの廃止済みファイルに対して安全パス・スキーマ・重み検証を維持しつつ、現行 `progress.json` の実ファイル存在検査を維持）
- 検証結果（`web/` 削除後）:
  - `cargo build -p ts5250-desktop -p ts5250-server --offline --locked` & `cargo test -p ts5250-server --test server built_vue_shaped_static_assets_are_served_with_healthz --offline --locked` — PASS
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts` & `bun test ui/test/` — PASS (`57 pass / 0 fail`)
  - `python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` — PASS (`OK 96.9% / full 78.6%`, `12 tests OK`)
  - `env -u WAYLAND_DISPLAY DISPLAY=:98 GDK_BACKEND=x11 aidev smoke` — PASS (`smoke: pass (exit 0, 19 本)`)
  - Linux `scripts/vue-webview-smoke.py` — PASS (全 9 シナリオ `true`)
  - Linux `scripts/terminal-webview-smoke.py`（`--vue` なし既定起動） — PASS (全 11 項目 `true`)
  - Windows `cargo.exe build -j 4 -p ts5250-desktop --offline --locked --target-dir "$env:TEMP\rs5250-win-target"` + `scripts\windows-smoke.ps1` (5/5) + `scripts\vue-webview-smoke.py` (9/9) — PASS
  - 独立 taskcheck (R1: 1 finding 修正)
