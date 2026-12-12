# Requirements — `20261212-native-vue-windows-ui`

## 目的
移行進捗台帳（`docs/migration/progress.json`）における Windows x86_64 既存 Vue.js UI 結合経路 `T13.customization-windows`（外観・キー割当・暗号化マクロ）および `T13.host-ui-windows`（ホスト一覧・SQL・IFS・スプール・コマンド全 5 ペイン）について、既存 Vue.js ビルド資産（`ui/dist/`）を一切再発明せずそのまま再利用し、native Windows 11 x86_64 MSVC 環境（`ts5250-server.exe`・Microsoft Edge Chromium CDP・Node なし PATH）で結合検証と独立最終レビューを完了する。

## 対象範囲
- 対象経路:
  - `T13.customization-windows`（重み `1/28`）
  - `T13.host-ui-windows`（重み `1/28`）
- 対象 OS / アーキテクチャ: Windows x86_64 MSVC（Linux 非回帰も確認）
- 変更・追加対象:
  - `scripts/customization-webview-smoke.py`（既存 Linux WebKitGTK 経路を維持しつつ、native Windows `ts5250-server.exe` + Microsoft Edge CDP 実行モードを追加）
  - `scripts/host-ui-webview-smoke.py`（既存 Linux WebKitGTK 経路を維持しつつ、native Windows `ts5250-server.exe` + Microsoft Edge CDP 実行モードを追加）
  - `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/before-20261212-vue-windows-ui.json`
- 対象外:
  - 新規 UI の作成や既存 Vue コンポーネントの置換（`ui/dist/` の既存 Vue 資産をそのまま配信・検証する）
  - 実 IBM i ホスト接続・OS IME 入力・通常配信先 `web/` の切替

## 受け入れ基準（AC）

- [ ] AC1: （Windows MSVC サーバー結合試験）native Windows x86_64 MSVC 上で `cargo.exe test -p ts5250-server --test customization --test host_api --offline --locked` が警告・失敗ゼロで通過すること。
- [ ] AC2: （`T13.customization-windows` 実 Edge/Chromium 結合検証）native Windows Python（`C:\Windows\py.exe -3 -I`）から `scripts/customization-webview-smoke.py` を Node なし PATH で実行し、`ts5250-server.exe --web-root ui\dist` 上の既存 Vue 画面（`DesignMenu.vue` / `KeybindingsPanel.vue` / `MacroMenu.vue`）でテーマ再起動永続化（サーバー再起動含む）・スキン/システム名表示・キー割当追加/リロード/削除/`macro:<id>` 発火・マクロ記録（通常+秘匿欄）/暗号化保存（ディスク平文非露出）/リロード永続化/改名/再生（サーバー側復号差し込みによる合成 TN5250 ホストへの EBCDIC 到達）/削除を完了すること。
- [ ] AC3: （`T13.host-ui-windows` 実 Edge/Chromium 結合検証）native Windows Python（`C:\Windows\py.exe -3 -I`）から `scripts/host-ui-webview-smoke.py` を Node なし PATH で実行し、`ts5250-server.exe --web-root ui\dist` 上の既存 Vue 画面（`LauncherPane` / `HostListPane` / `SqlPane` / `IfsPane` / `SpoolPane` / `CommandPane`）で合成 Hostserver 全 5 ペイン描画・`422 HOST_REJECTED`・TLS fail-closed `409 CONFLICT`・ログアウト時の資格情報/タブ消去・旧 URL 通信 0 件を完了すること。
- [ ] AC4: （Linux 非回帰・証跡・独立最終レビュー・台帳更新）Linux 上で既存 WebKitGTK 経路の `DISPLAY=:98 /usr/bin/python3 scripts/customization-webview-smoke.py`・`DISPLAY=:98 /usr/bin/python3 scripts/host-ui-webview-smoke.py` および `DISPLAY=:98 aidev smoke` が回帰なく通過し、対象 HEAD・バイナリ SHA-256・全検証コマンドと出力・未確認範囲を `task-results.md` / `test-result.md` へ記録し、独立最終レビュー承認後に前回スナップショットを保存して `docs/migration/progress.json` の `T13.customization-windows` と `T13.host-ui-windows` を受入済みへ更新し、`migration-progress.py --write` / `--check` および `test_migration_progress.py` を通過させること。
