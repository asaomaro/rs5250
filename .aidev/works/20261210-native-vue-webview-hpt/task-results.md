# タスク検証

## T1: Linux 実 WebView HPT 検証（`scripts/terminal-webview-smoke.py --printer --printer-hpt`）
- `scripts/terminal-webview-smoke.py` に `--printer-hpt`・`printer_hpt_host`・`verify_printer_hpt` を追加（`transform_to: "*HP4"`, `output_mode: "confirm"`）
- 実行: `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop --web-root web --account-server target/debug/ts5250-server --printer --printer-hpt --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`
  - 結果: exit 0（2 回連続成功、`engine: "webkitgtk"`, `node_tools_removed_from_path: true`, `printer_hpt_no_preview: true`, `printer_hpt_file_saved: true`, `printer_hpt_bytes_exact: true`, `printer_hpt_written_and_cancel_wire: true`, `printer_hpt_disconnect_and_logout_cleared: true`, `fixture_filename: "ts5250-report-1.prn"`）
- SCS 回帰: 同 `--printer --printer-download-only`
  - 結果: exit 0（2 回連続成功、`fixture_filename: "ts5250-report-1.html"`）
- 製品コード（`crates/`・`web/`）への修正不要を確認
