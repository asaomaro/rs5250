# Task Results — `20261212-native-webview2-windows-batch`

- 対象 HEAD（分岐元）: `c7ba6bc`
- 実行環境: native Windows 11 x86_64 MSVC (`cargo 1.100.0`), native Windows Python (`C:\Windows\py.exe -3 -I`, Python 3.14.0), Microsoft Edge WebView2 Runtime
- バイナリ SHA-256:
  - `ts5250-desktop.exe`: `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`
  - `ts5250-server.exe`: `f533c2b0ba0dba6189fdc0346026c0a2ccac26582fb5a58dbca93c1cb8ab9c8d`

## T1: 標準ライブラリ WebView2 CDP クライアント・`server.rs` 調整（AC1, AC2）
- `scripts/terminal-webview-smoke.py`:
  - `import websocket` 不在時に動作する Python 3 標準ライブラリ RFC 6455 WebSocket クライアント `_StdlibWebSocket`（マスク付きテキスト/PONG/CLOSE、`settimeout`、継続フレーム連結）を追加。
  - `verify_printer_hpt()` の Windows 分岐で `ArrowDown` 後に不足していた `browser.key('Tab', 'Tab', 9)` を補完。
- `crates/server/tests/server.rs`:
  - `saved_display()` の待機上限を Windows 時 10 秒（Linux 3 秒維持）へ調整し、閉鎖ループバックポートへの SYN 再送遅延に対応。

## T2: native Windows 実 WebView2 2 経路 2 回連続検証（AC2, AC3, AC4）
1. `cargo.exe test -j 4 -p ts5250-server --test server associated --offline --locked --target-dir "$env:TEMP\rs5250-win-target"`
   - 終了コード: `0`（`6 passed; 0 failed`）
2. `C:\Windows\py.exe -3 -I scripts\terminal-webview-smoke.py --binary <desktop.exe> --account-server <server.exe> --associated-failure`（2 回連続、各回 standard + enhanced 両プロファイル）
   - 終了コード: `0`（2 回連続全通過）
   - 出力: `{"engine": "webview2", "node_tools_removed_from_path": true, "associated_failed_fallback_display_and_notice": true, "associated_timeout_fallback_display_and_notice": true, "no_ibmassocprt_wire": true, "keyboard_aid_and_disconnect": true}`
3. `C:\Windows\py.exe -3 -I scripts\terminal-webview-smoke.py --binary <desktop.exe> --account-server <server.exe> --printer --printer-hpt`（2 回連続、各回 standard + enhanced 両プロファイル）
   - 終了コード: `0`（2 回連続全通過）
   - 出力: `{"engine": "webview2", "node_tools_removed_from_path": true, "printer_hpt_no_preview": true, "printer_hpt_file_saved": true, "printer_hpt_bytes_exact": true, "printer_hpt_written_and_cancel_wire": true, "printer_hpt_disconnect_and_logout_cleared": true, "fixture_filename": "ts5250-report-1.prn"}`
