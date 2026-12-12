# Research — `20261212-native-webview2-windows-batch`

## 1. `scripts/terminal-webview-smoke.py` の既存 Windows WebView2 CDP 実装
- `scripts/terminal-webview-smoke.py` はすでに `windows = sys.platform == 'win32'` の全分岐と `WebView2` CDP クラスを備えており、`--associated-failure`、`--printer-hpt`、`--printer-download-only`、`--printer-io`、`--multiprotocol` を実装済みである。
- `WebView2.__init__`（530 行目）のみ外部パッケージ `websocket`（`websocket.create_connection(url, timeout=3, suppress_origin=True)`、`send()`、`recv()`、`close()`）を呼んでおり、標準ライブラリのみの `py -3 -I` 環境では `ModuleNotFoundError: No module named 'websocket'` となっていた。
- RFC 6455 WebSocket クライアント（HTTP Upgrade ハンドシェイク + マスク付きクライアントテキストフレーム送信 + サーバーフレーム受信・PING→PONG 応答・CLOSE 処理）は Python 3 標準ライブラリ（`socket`, `base64`, `hashlib`, `os`, `struct`, `urllib.parse`）のみで約 65 行で実装できる。

## 2. `crates/server/tests/server.rs` の Windows 関連プリンター試験
- `cargo.exe test -p ts5250-server --test server associated --offline --locked` では 6 試験中 5 試験が即座に通過し、`associated_display_falls_back_on_timeout_and_distinguishes_display_failure_and_cancel` のみ `saved_display`（1972 行目）の 3 秒タイムアウトで失敗した。
- 原因: Windows ループバック TCP では閉鎖ポートへの接続拒否（`WSAECONNREFUSED`）が SYN 再送のため約 2 秒かかり、2 接続連続（`dead_printer` + `dead_display`）で約 4 秒を要するため。`saved_display` の待機上限を Windows 時 10 秒（Linux 3 秒維持）へ広げることで解消できる。
