# Decisions — `20261212-native-webview2-windows-batch`

## D1: `terminal-webview-smoke.py` の WebView2 CDP 接続に Python 標準ライブラリ RFC 6455 フォールバックを追加
- 外部パッケージ（`websocket-client`）を要求せず `py -3 -I` 隔離モードで完結させるため、`import websocket` 失敗時のみ使用する最小 RFC 6455 クライアントを `scripts/terminal-webview-smoke.py` へ同梱する。
- 既存の `terminal-webview-smoke.py` のテスト契約・Linux X11 経路は一切変更しない。
