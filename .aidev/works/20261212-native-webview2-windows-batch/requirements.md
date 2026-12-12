# Requirements — `20261212-native-webview2-windows-batch`

## 目的
移行進捗台帳（`docs/migration/progress.json`）における Windows x86_64 実 WebView2 結合経路 `T10.association-failure-windows` および `T13.printer-hpt-windows` について、既存の結合検証スクリプト `scripts/terminal-webview-smoke.py` の Windows WebView2 CDP 接続を Python 標準ライブラリのみで動作可能にし、native Windows 11 x86_64 MSVC 環境の実 WebView2（`ts5250-desktop.exe`）上で両経路を 2 回連続検証・受入完了する。

## 対象範囲
- 対象経路:
  - `T10.association-failure-windows`（重み `1/12`）
  - `T13.printer-hpt-windows`（重み `1/56`）
- 対象 OS / アーキテクチャ: Windows x86_64 MSVC（Linux 回帰なしも確認）
- 変更対象:
  - `scripts/terminal-webview-smoke.py`（`websocket` 外部パッケージ不在時に動作する Python 3 標準ライブラリ RFC 6455 WebSocket クライアントフォールバック追加、および `verify_printer_hpt` Windows 分岐の `Tab` フォーカス移動補完）
  - `crates/server/tests/server.rs`（Windows ループバック接続拒否 SYN 再送遅延に対応する `saved_display` 待機上限調整）
  - `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/before-20261212-webview2-windows-batch.json`
- 対象外（別 work で実 OS ダイアログ / 実 OS クリップボードを個別に検証する）:
  - `T5.save-dialog-windows`（実 Windows 保存ダイアログの取消・既存ファイル保全）
  - `T5.print-windows`（実 Windows 印刷ダイアログの取消・フォーカス復帰）
  - `T5.clipboard-windows`（実 Win32 OS クリップボードからの貼付け）
  - 実 IBM i ホスト接続・OS IME 入力（`T5.ime-windows`）

## 受け入れ基準（AC）

- [ ] AC1: （標準ライブラリ WebView2 CDP クライアント）`scripts/terminal-webview-smoke.py` が外部 `websocket` パッケージなしで native Windows Python（`C:\Windows\py.exe -3 -I`）から WebView2 DevTools Protocol へ接続・送受信・タイムアウト設定・クローズできること。
- [ ] AC2: （`T10.association-failure-windows`）Windows MSVC で `crates/server` の関連プリンター結合試験（`cargo.exe test -p ts5250-server --test server associated --offline --locked` 全 6 件）が通過し、さらに native Windows 実 WebView2 上で `scripts/terminal-webview-smoke.py --associated-failure` が 2 回連続で通過すること。
- [ ] AC3: （`T13.printer-hpt-windows`）native Windows 実 WebView2 上で `scripts/terminal-webview-smoke.py --printer --printer-hpt`（HPT `*HP4` 非プレビュー・不透明バイト一致・ダウンロード時 EOJ 未送信・明示 `written`/`cancel`・切断後消去・ログアウト後 401）が 2 回連続で通過すること。
- [ ] AC4: （非回帰・証跡・独立最終レビュー・台帳更新）`DISPLAY=:98 aidev smoke` が回帰なく通過し、対象 HEAD・バイナリ SHA-256・全検証コマンドと出力・未確認範囲を `task-results.md` / `test-result.md` へ記録し、独立最終レビュー承認後に前回スナップショットを保存して `docs/migration/progress.json` の `T10.association-failure-windows` と `T13.printer-hpt-windows` を受入済みへ更新し、`migration-progress.py --write` / `--check` および `test_migration_progress.py` を通過させること。
