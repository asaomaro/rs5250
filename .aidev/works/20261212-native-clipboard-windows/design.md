# Design — `20261212-native-clipboard-windows`

## 1. Windows 実 OS クリップボード結合検証スクリプト（`scripts/native-clipboard-windows.py`）(AC1〜AC3)
- native Windows Python（`C:\Windows\py.exe -3 -I`）から実行する Python 3 標準ライブラリ + Win32 `ctypes` のみのスクリプト。
- 引数:
  - `--desktop`: 既定 `Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug" / "ts5250-desktop.exe"`
  - `--web-root`: 既定 `ROOT / "ui" / "dist"`（既存 Vue.js ビルド資産 `VtPane.vue`）
  - `--rounds`: 既定 `2`
- Win32 実 OS クリップボード操作（AC1）:
  - `get_win_clipboard_text()` / `set_win_clipboard_text(text)` を `user32` (`OpenClipboard`, `EmptyClipboard`, `GetClipboardData`, `SetClipboardData`, `CloseClipboard`, `IsClipboardFormatAvailable`) と `kernel32` (`GlobalAlloc`, `GlobalLock`, `GlobalUnlock`, `GlobalFree`) で実装（ロック競合時は短時間リトライ）。
  - 実行前に既存クリップボード文字列を退避し、`finally` で必ず復元する。
  - テスト文字列 `WinClip-2026-PasteOK-R<round>` を Win32 実 OS クリップボードへ設定し、`get_win_clipboard_text()` の一致を確認する（JS 側へはこの文字列を一切渡さない）。
- 実 WebView2 起動・VT 接続・実 OS クリップボード貼付け・予約キー・終了（AC2, AC3）:
  - Node なし PATH（`C:\Windows\System32;C:\Windows`）および `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<free_port>`、`CREATE_NEW_PROCESS_GROUP` で `ts5250-desktop.exe --web-root ui\dist --state-dir <tmp> --smoke-test` を起動する。
  - `server-ready` / `vue-ready` を待ち、HTTP `PUT /api/settings` で合成ループバック VT ホスト向けシステム・VT セッションを登録する。
  - 標準ライブラリ RFC 6455 WebSocket で WebView2 CDP へ接続し、`Page.reload` で設定反映後にランチャーから VT セッションを開き、合成 VT ホストが `ESC[?2004hVT-READY\r\n` を送出して既存 Vue `VtPane.vue` 画面に `VT-READY` が表示されるまで待つ。
  - `Page.bringToFront` + `VtPane` フォーカス確定後、CDP `Input.dispatchKeyEvent(type="rawKeyDown", key="v", code="KeyV", windowsVirtualKeyCode=86, modifiers=2, commands=["paste"])` + `keyUp` を送信し、合成 VT ホストが bracketed paste 境界付きの実 OS クリップボード本文 `b"\x1b[200~WinClip-2026-PasteOK-R<round>\x1b[201~"` を受信することを確認する。
  - 続いて同一セッション上で予約キー `ArrowUp`（`ESC[A`）および `Enter`（`\r`）を送信し、合成 VT ホストが両方を受信することを確認する。
  - タブの閉じる操作または明示切断を行い、さらに `CTRL_BREAK_EVENT` で `ts5250-desktop.exe` を通常終了（終了コード `0`）させ、HTTP 待受け閉鎖および合成 VT ホストの TCP EOF を確認する。
  - 上記を 2 ラウンド連続で実行する。

## 2. 非回帰・証跡・独立最終レビュー・台帳更新 (AC4)
- `DISPLAY=:98 aidev smoke` を通過させ、対象 HEAD・`ts5250-desktop.exe` SHA-256・2 ラウンド分の検証出力・未確認範囲を `task-results.md` / `test-result.md` へ記録する。
- 独立最終レビュー承認後に前回スナップショット `docs/migration/snapshots/before-20261212-clipboard-windows.json` を保存し、`docs/migration/progress.json` の `T5.clipboard-windows` を受入済みへ更新し、`migration-progress.py --write`/`--check` と `test_migration_progress.py` を通過させる。

## 3. 要件（AC）との対応
- AC1 → 1 節 Win32 クリップボード設定・検証・復元
- AC2 → 1 節 実 WebView2 + 既存 Vue `VtPane.vue` + bracketed paste 本文受信
- AC3 → 1 節 予約キー（`ArrowUp` / `Enter`）・切断・`CTRL_BREAK_EVENT` 終了・2 ラウンド連続
- AC4 → 2 節（`aidev smoke`・証跡・独立最終レビュー・台帳更新）
