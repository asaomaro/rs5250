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
