# Tasks — `20261212-native-webview2-windows-batch`

- [x] T1: `scripts/terminal-webview-smoke.py` へ Python 標準ライブラリ RFC 6455 WebSocket クライアントフォールバックおよび `verify_printer_hpt` Windows `Tab` 移動を追加し、`crates/server/tests/server.rs` の Windows ループバック接続拒否待機時間を調整する
      AC: AC1, AC2
- [x] T2: native Windows 実 WebView2 上で `server` associated 6 試験、`--associated-failure`（2 回連続）、`--printer --printer-hpt`（2 回連続）を直列実行・検証し、`aidev smoke` 非回帰と証跡・独立最終レビュー・台帳更新を完了する
      AC: AC2, AC3, AC4
