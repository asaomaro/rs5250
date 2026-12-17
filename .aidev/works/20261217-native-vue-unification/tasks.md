# タスク: 製品Webを既存Vue（ui/dist）へ一本化する

## テスト方針
- 変更範囲に合わせて該当 crate・スクリプト・Vue 単体/結合試験を実行し、正式受入として Linux（WebKitGTK + 専用 Xvfb）および Windows（WebView2 + `py.exe`）の両 OS で `ui/dist` を検証する。
- Node 無し PATH（Bun）で `ui/build.ts` と `bun test ui/test/`（`native-provenance.test.ts` 含む）を実行し、`ui/src/styles.css`・`.woff2` の無改変を確認する。
- 秘密・実機本文を記録しない。`T2`（関連プリンター所有/権限・EOJ 状態）と `T6`（`web/`・probe 削除）は taskcheck を実施する。

## タスク一覧

- [x] T1: 起動確認・既定配信先・Rust サーバー契約試験を `ui/dist` へ切替
  - 対象: `scripts/native-smoke.py`, `scripts/windows-smoke.ps1`, `scripts/windows-smoke-checks.ps1`, `scripts/native-authority-smoke.py`, `scripts/native-multiprotocol-live.py`, `scripts/native-lifecycle-linux.py`, `scripts/native-resource-benchmark-linux.py`, `crates/server/tests/server.rs`
  - 壊れ得る操作: Rust 単独 HTTP / Tauri 起動・終了・起動失敗回収・認証初期化・マルチプロトコル API 起動
  - 検証: `cargo test -p ts5250-server --test server --offline --locked`、Node 無し PATH で `bun ui/build.ts`、`DISPLAY=:98 aidev smoke`、Windows `powershell.exe -File scripts/windows-smoke-checks.ps1`
  AC: AC1, AC2

- [x] T2: 既存 Vue の 3 ギャップ結線（関連プリンター・5250 拡張スクロールバー/ポインター・PrinterPane 安全 UI）と provenance 更新
  - 対象: `ui/src/native/{api.ts,printer-client.ts,terminal-client.ts,vue-session.ts,screen.ts}`, `ui/src/stores/{systems.ts,sessions.ts}`, `ui/src/session-controller.ts`, `ui/src/components/{EmulatorPane.vue,ScreenGrid.vue,PrinterPane.vue}`, `ui/test/`, `ui/provenance.json`
  - 壊れ得る操作: 5250 通常入力・保存設定 CRUD・拡張選択欄・スクロールバー操作・ポインター・プリンター SCS/HPT 出力判断・関連プリンター切替・ログアウト消去
  - 検証: Node 無し PATH で `bun ui/build.ts`、`bun test ui/test/`、`scripts/native-vue-client-smoke.py`、taskcheck（関連プリンター所有・EOJ 確認境界）
  AC: AC2, AC3

- [x] T3: Desktop Vue probe 拡張と Linux 実 WebView・寿命/資源再計測（`ui/dist`）
  - 対象: `crates/desktop/src/main.rs`, `scripts/terminal-webview-smoke.py`
  - 壊れ得る操作: Tauri `--smoke-test` 観測境界、Linux WebKitGTK での 5250 キー・拡張欄/スクロールバー/ポインター・TN3270・VT（X11 クリップボード貼付/リサイズ）・5250 プリンター（SCS/HPT/OS 印刷/EOJ）・関連プリンター（切替/失敗通知）、Linux 寿命/資源計測
  - 検証: `cargo build -p ts5250-desktop -p ts5250-server --offline --locked`、Linux Xvfb で `terminal-webview-smoke.py` の Vue 全シナリオ、`native-lifecycle-linux.py`、`native-resource-benchmark-linux.py`
  AC: AC3

- [x] T4: Windows 実 WebView2（`ui/dist`）での Vue 全シナリオ・起動確認の再取得
  - 対象: `scripts/terminal-webview-smoke.py`（Windows 差分があれば最小調整）, `scripts/windows-smoke.ps1`
  - 壊れ得る操作: Windows WebView2 での起動・終了、5250 キー・拡張欄/スクロールバー/ポインター・TN3270・VT・5250 プリンター（SCS/HPT/OS 印刷/EOJ）・関連プリンター（切替/失敗通知）
  - 検証: Windows `cargo.exe build -p ts5250-desktop -p ts5250-server --offline --locked`、`windows-smoke.ps1`、`py.exe -3 -I scripts/terminal-webview-smoke.py` の Vue 全シナリオ
  AC: AC2, AC3

- [x] T5: 進捗台帳の Vue 証拠差替えと規約・参照文書の `ui/dist` 化
  - 対象: `docs/migration/{progress.json,progress.md,snapshots/before-20261217-vue-unification.json}`, `AGENTS.md`, `README.md`, `ui/README.md`, `docs/reference/{api-contract-coverage,native-settings-state,native-application-authority,windows-native-verification,native-resource-operations-linux}.md`
  - 壊れ得る操作: 移行進捗台帳の整合・受入証拠参照（受入取消が生じる場合は本タスクで停止し `web/` 削除へ進まない）
  - 検証: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`、`progress.json` の `web/` 参照 0 件確認
  AC: AC1, AC4

- [x] T6: `web/` および `#foundation` 専用コードの削除と削除後再検証
  - 対象: `web/`（7 ファイル削除）, `crates/desktop/src/main.rs`（`#foundation` 分岐削除）, `scripts/terminal-webview-smoke.py`（`web/` 専用分岐削除）
  - 壊れ得る操作: `web/` 不在環境での Rust ビルド・Node 無し Bun ビルド・`aidev smoke`・Vue 実 WebView 操作
  - 検証: `cargo build -p ts5250-desktop -p ts5250-server --offline --locked`、`cargo test -p ts5250-server --test server --offline --locked`、Node 無し `bun ui/build.ts` + `bun test ui/test/`、`DISPLAY=:98 aidev smoke`、Linux/Windows 代表 Vue WebView 再実行、taskcheck
  AC: AC1, AC5
