# Design — `20261212-native-webview2-windows-batch`

## 1. Python 標準ライブラリ RFC 6455 WebSocket クライアント（`scripts/terminal-webview-smoke.py`）(AC1)
- `WebView2.__init__` で `import websocket` が `ModuleNotFoundError` となった場合、同ファイル内の `_StdlibWebSocket` へフォールバックする。
- `_StdlibWebSocket(ws_url, timeout=3)`:
  - `urlsplit` で `ws://host:port/path` を解析し、`socket.create_connection((host, port), timeout=timeout)` で TCP 接続。
  - `Sec-WebSocket-Key`（16 バイト乱数の Base64）を送り、`101 Switching Protocols` と `Sec-WebSocket-Accept`（`SHA1(key + GUID)` の Base64）を検証する（`Origin` ヘッダは送らず `suppress_origin=True` と同等）。
  - `send(text)`: クライアント→サーバーの FIN + テキストフレーム（opcode `0x81`、必須 4 バイトマスク適用、125 / 16bit / 64bit 長さエンコード）を送出。
  - `recv()`: サーバー→クライアントのフレーム（継続フレーム連結、PING `0x9` へのマスク付き PONG `0xA` 自動応答、CLOSE `0x8` 検出）をデコードして UTF-8 文字列を返す。
  - `settimeout(timeout)`: 下位ソケットのタイムアウトを更新。
  - `close()`: マスク付き CLOSE フレーム（opcode `0x88`）送信後にソケットを閉じる（RFC 6455 に従いクライアント→サーバーの全フレームに 4 バイトマスクを適用）。
- `verify_printer_hpt()` の `if windows:` 分岐で `ArrowDown` 後に `browser.key('Tab', 'Tab', 9)` を送信し、Linux 分岐と同様に `#printer-download` へフォーカスを移動させる。

## 2. `crates/server/tests/server.rs` の Windows ループバック接続拒否タイムアウト整合 (AC2)
- `saved_display()`（`crates/server/tests/server.rs:1972`）の待機上限を `if cfg!(windows) { Duration::from_secs(10) } else { Duration::from_secs(3) }` とし、Windows の閉鎖ループバックポート SYN 再送遅延（約 2 秒/接続）に対応する。

## 3. native Windows 実 WebView2 2 経路の実行検証 (AC2, AC3)
- native Windows PowerShell / native Windows Python（`C:\Windows\py.exe -3 -I`）から以下を直列実行する:
  1. `cargo.exe test -j 4 -p ts5250-server --test server associated --offline --locked --target-dir "$env:TEMP\rs5250-win-target"`（6 passed）
  2. `scripts\terminal-webview-smoke.py --binary <desktop.exe> --account-server <server.exe> --associated-failure`（2 回連続、`T10.association-failure-windows`）
  3. `scripts\terminal-webview-smoke.py --binary <desktop.exe> --account-server <server.exe> --printer --printer-hpt`（2 回連続、`T13.printer-hpt-windows`）

## 4. 非回帰・証跡・独立最終レビュー・台帳更新 (AC4)
- `DISPLAY=:98 aidev smoke` を通過させ、対象 HEAD・バイナリ SHA-256・全コマンド出力・未確認範囲を `task-results.md` / `test-result.md` へ記録する。
- 独立最終レビュー承認後に前回スナップショット `docs/migration/snapshots/before-20261212-webview2-windows-batch.json` を保存し、`docs/migration/progress.json` の `T10.association-failure-windows` および `T13.printer-hpt-windows` を受入済みへ更新し、`migration-progress.py --write`/`--check` と `test_migration_progress.py` を通過させる。

## 5. 要件（AC）との対応
- AC1 → 1 節（`_StdlibWebSocket` + `verify_printer_hpt` Tab 移動）
- AC2 → 2 節 + 3 節 1–2 項（`server` associated 6 試験 + `--associated-failure` 2 回）
- AC3 → 3 節 3 項（`--printer --printer-hpt` 2 回）
- AC4 → 4 節（`aidev smoke`・証跡・独立最終レビュー・台帳更新）
