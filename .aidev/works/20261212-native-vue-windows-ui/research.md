# Research — `20261212-native-vue-windows-ui`

## 1. 既存 Linux Vue 結合検証スクリプトの構造
- `scripts/customization-webview-smoke.py`（677 行）および `scripts/host-ui-webview-smoke.py`（1006 行）は、いずれも `ts5250-server --web-root ui/dist`（既存 Vue.js ビルド資産）を Node なし PATH で起動し、ブラウザドライバ（`Harness` / `WebViewDriver`）越しに `eval_js` / `reload` / `wait_until` / `wait_js` を実行する構造になっている。
- Linux 専用なのはファイル先頭の `import gi` / `Gtk` / `WebKit2` とブラウザドライバクラス、および `ts5250-server` の既定パス・`PATH` 環境変数・`encoding="utf-8"` のみであり、合成 TN5250 ピア・合成 IBM i Hostserver ピア・テスト用リバースプロキシ・全 Vue DOM アサーションロジックは 100% OS 非依存の Python 標準ライブラリで書かれている。

## 2. Windows 11 Microsoft Edge CDP による同一シナリオ実行
- Windows 11 に `C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe` が標準搭載されていることを確認済み。
- `msedge.exe --headless=new --no-first-run --no-default-browser-check --disable-gpu --user-data-dir=<tmp> --remote-debugging-port=<port> --window-size=1200,760 <url>` で隔離プロファイル起動し、`scripts/terminal-webview-smoke.py` と同等の Python 3 標準ライブラリ RFC 6455 WebSocket クライアント経由で CDP `Runtime.evaluate`（`returnByValue: True`）および `Page.reload` を呼ぶことで、外部パッケージ不要（`py -3 -I`）で既存の全 Vue アサーションをそのまま Windows 上で実行できる。
- `crates/server/tests/customization.rs`（3/3）および `crates/server/tests/host_api.rs`（5/5）が Windows MSVC で警告ゼロ・全通過することも確認済み。
