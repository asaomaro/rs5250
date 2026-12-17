# 調査: 製品Webを既存Vue（ui/dist）へ一本化する

## 1. 調査対象と前提
- 対象リポジトリ: `/workspaces/ts5250-rust`（HEAD `ff4d071`）
- 移行元: `../ts5250`（`c4b69ea4dd84aedf6a016b81a8656806d6867157`、読取専用）
- 確認した環境ツール:
  - Bun（Node 非依存 Vue ビルド）: `/tmp/rs5250-vue-research/bun-linux-x64/bun`
  - Linux 専用 Xvfb: `/tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`
  - Windows ツールチェーン: `/mnt/c/Users/makku/.cargo/bin/cargo.exe`, `/mnt/c/Windows/py.exe`
  - `ui/dist/` はビルド済み成果物が存在（ただし Git 追跡対象外であり、`ui/build.ts` で再現する）

## 2. `web/` 依存箇所の全量棚卸し

### 2-1. コード・スクリプト・設定
| 種別 | 箇所 | 依存内容 |
|---|---|---|
| Rust 結合試験 | `crates/server/tests/server.rs:1817-1832` | `repo_foundation_assets_are_served_directly_without_a_frontend_build` が `../../web` と `id="foundation"` を直接検証 |
| Desktop probe | `crates/desktop/src/main.rs:118-252, 493-496, 516-545` | `--smoke-test` の `#foundation` 分岐（`webview-ready`, `authority-ui`, `vt-size`, `printer-ui`, `association-ui`）。Vue 向け `vue-ready` / `vue-ui` は `65-116, 497-515` に既存 |
| smoke 設定 | `.aidev/config.yml:4-6` | `native-smoke.py`, `native-authority-smoke.py`, `native-multiprotocol-live.py --self-check` |
| Python smoke | `scripts/native-smoke.py:51-53, 148, 206-207, 219` | default `ROOT / 'web'`, `id="foundation"`, `webview-ready` |
| PS1 smoke | `scripts/windows-smoke.ps1:6, 132-134, 254, 400-401` | default `web`, `id="foundation"`, `webview-ready` |
| PS1 test | `scripts/windows-smoke-checks.ps1:43-50` | `webview-ready` (`foundation: true`) JSON 契約試験 |
| Python smoke | `scripts/native-authority-smoke.py:59` | `--web-root web` ハードコード（HTTP API のみ使用） |
| Python smoke | `scripts/native-multiprotocol-live.py:41` | `--web-root web` ハードコード（HTTP API のみ使用） |
| Python smoke | `scripts/native-lifecycle-linux.py:227, 259, 321, 394` | default `ROOT / 'web'`, `authority-ui` 待機（Win 版 `native-lifecycle-windows.py` は既に `ui/dist` + `vue-ready`/`vue-ui`） |
| Python smoke | `scripts/native-resource-benchmark-linux.py:531, 573, 641, 712` | default `ROOT / 'web'`, `authority-ui` 待機（Win 版 `native-resource-benchmark-windows.py` は既に `ui/dist` + `vue-ready`/`vue-ui`） |
| Python smoke | `scripts/terminal-webview-smoke.py:2173` | default `ROOT / 'web'`。`--vue` 以外の全モードが `web/` DOM・probe 依存 |

> 非依存の確認済み: `scripts/scs-html-native.{py,ps1}`, `scripts/save-dialog-*-smoke.py`, `scripts/hllapi-windows-smoke.py` は一時生成 HTML のみ使用。`scripts/package-{linux,windows}.py`, `scripts/host-ui-webview-smoke.py`, `scripts/customization-webview-smoke.py`, `scripts/ime-*-smoke.py`, `scripts/native-clipboard-windows.py`, `scripts/native-lifecycle-windows.py`, `scripts/native-resource-benchmark-windows.py` は既に `ui/dist` が既定。

### 2-2. 規約・ドキュメント
- `AGENTS.md:49`（起動確認の `web/` 記述）
- `README.md:14, 24, 27-28`, `ui/README.md:19`
- `docs/reference/{api-contract-coverage,native-settings-state,native-application-authority,windows-native-verification,native-resource-operations-linux}.md`

## 3. `docs/migration/progress.json` の `web/` 依存経路と Vue 証拠の現状

| 区分 | 該当経路 ID | 現状と必要な対応 |
|---|---|---|
| A. 起動・API のみ（`ui/dist` 切替 + 再実行で完結） | `T1.workspace`, `T2.owned-start-stop-{linux,windows}`, `T2.owned-failure-{linux,windows}`, `T3.startup-probe`, `T4.desktop-{linux,windows}`, `T12.tn3270-anonymous-{linux,windows}`, `T12.vt-anonymous-{linux,windows}`, `T13.access-{linux,windows}` | `native-smoke.py`, `windows-smoke.ps1`, `native-authority-smoke.py`, `native-multiprotocol-live.py` を `ui/dist` + `vue-ready` へ切替・両 OS 検証 |
| B. Linux 寿命・資源計測（Win は `ui/dist` 済） | `T5.lifecycle-linux`, `T6.{idle,active,long-run}-linux` | `native-lifecycle-linux.py` / `native-resource-benchmark-linux.py` を Win 版と同じ `ui/dist` + `vue-ready`/`vue-ui` へ揃えて再計測 |
| C. 5250 基本キー・表示（Vue 既存、`--vue` 拡充） | `T5.keyboard-{linux,windows}`, `T10.display-{linux,windows}` | `terminal-webview-smoke.py --vue` に Tab/Shift+Tab/矢印/Enter/F キー網羅を含め、Linux + Windows で実行 |
| D. 5250 拡張欄・スクロールバー・ポインター（**Vue 結線ギャップあり**） | `T5.extended-{linux,windows}`, `T10.extended-{linux,windows}` | `ScreenGrid.vue` + `session-controller.ts` へ `scrollbar_click` / `scrollbar_drag` / `pointer` / `scroll_choice` を結線し、両 OS 実 WebView で検証 |
| E. TN3270 / VT / Linux クリップボード（Vue 結線済、実 WebView 未取得） | `T5.clipboard-linux`, `T12.tn3270-operation-{linux,windows}`, `T12.vt-operation-{linux,windows}`, `T13.terminal-{linux,windows}` | 既存 Vue（`ScreenGrid.vue`, `VtPane.vue`）で 3270 操作・VT 操作/リサイズ・Linux X11 クリップボード貼付を両 OS 実 WebView で検証 |
| F. 5250 プリンター SCS/HPT・OS 印刷（**PrinterPane 安全 UI ギャップあり**） | `T5.print-{linux,windows}`, `T13.printer-manual-{linux,windows}`, `T13.printer-hpt-{linux,windows}` | `PrinterPane.vue` に確認ダイアログ（Esc 取消・フォーカス復帰）・印刷後フォーカス復帰・プレビュー再読込・`evicted_jobs`/`uncertain` 表示を補完し、両 OS 実 WebView で検証 |
| G. 関連プリンター切替・失敗通知（**Vue 結線ギャップあり**） | `T10.association-failure-{linux,windows}`, `T13.printer-linked-{linux,windows}` | `ui/src/native/api.ts` へ `GET /api/terminals/{handle}/printer` 追加、`systems.ts` で関連付け設定許可、`EmulatorPane.vue` / `session-controller.ts` へ関連帳票切替・失敗/タイムアウト通知を結線し、両 OS 実 WebView で検証 |

## 4. `web/` との機能ギャップ詳細（既存 Vue 修正で埋める対象）
1. **関連プリンター結線**（`ui/src/native/api.ts`, `terminal-client.ts`, `vue-session.ts`, `stores/systems.ts`, `session-controller.ts`, `EmulatorPane.vue`）
   - Rust サーバーは `GET /api/terminals/{handle}/printer`（`none|device|connecting|unavailable(reason: failed|timeout)|ready(handle, label)`）と `display_options.associated_printer`（`Device` / `Session`）を既に提供済み。
2. **5250 拡張スクロールバー・ポインター結線**（`ui/src/components/ScreenGrid.vue`, `ui/src/session-controller.ts`）
   - `ui/src/native/api.ts:36-40` に `pointer`, `scroll_choice`, `scrollbar_click`, `scrollbar_drag` の型と送信経路が存在。`ScreenGrid.vue` 側は `gui.scrollBars` を `aria-hidden="true"` で描画するのみでイベント未結線。
3. **`PrinterPane.vue` のネイティブ安全 UI 補完**
   - EOJ 判断 (`written`/`cancel`) 前の `<dialog>` 確認（Esc 取消・フォーカス復帰）、OS 印刷後フォーカス復帰、プレビュー再読込ボタン、`evicted_jobs`/`abandoned_decision`/`uncertain` の状態表示。
4. **VT リサイズ検証**
   - `VtPane.vue` は `ResizeObserver` による自動リサイズ（`sendNativeVtResize`）を持つ。`web/` 固有の数値入力フォームは移植せず、実ペイン／ウィンドウ寸法変化で `resize` 送信とホスト側 `NAWS` を検証する。
5. **非保存直接接続 (`/api/terminal`)**
   - 元 Vue には存在しない `web/` 専用経路。保存セッション (`/api/terminals`) に統一するため、Vue へは追加せず smoke 側を保存接続前提へ移行する。

## 5. 未検証・制約事項
- ビルド済み `ui/dist` は現在 Git 管理外（`.gitignore` 対象）である点を確認する必要がある（`cargo test` やフレッシュチェックアウト後の `aidev smoke` が `ui/dist` を前提とする場合、手順・前提を design で明示する）。
