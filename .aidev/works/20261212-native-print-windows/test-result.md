# Test Result: 20261212-native-print-windows

- 対象 HEAD: `e6e1820` + 本 work 差分（`scripts/terminal-webview-smoke.py`）
- 受入経路への影響: `T5.print-windows`（`1/15`）を受入可能にする

## 実行結果

1. **Windows 11 WebView2 実印刷プレビュー取消 E2E（Node 非依存 PATH・2 ラウンド連続）**
   - コマンド: `C:\Windows\py.exe -3 -I scripts\terminal-webview-smoke.py --binary "$env:TEMP\rs5250-win-target\debug\ts5250-desktop.exe" --account-server "$env:TEMP\rs5250-win-target\debug\ts5250-server.exe" --web-root web --printer --printer-io`
   - 結果: **PASS**（exit 0、2 ラウンド連続、両ラウンドとも `engine: "webview2"`, `node_tools_removed_from_path: true`, `printer_preview: true`, `printer_confirmation_escape_and_focus: true`, `printer_confirmation_wire: true`, `printer_disconnect: true`, `printer_file_saved: true`, `printer_dialog_cancelled: true`, `fixture_filename: "ts5250-report-1.html"`）
2. **既存 Vue UI 印刷経路整合**
   - `ui/src/components/PrinterPane.vue:307-311` が `nativeFrameEl.value?.contentWindow?.print()`（`web/assets/printer.js:303` と同一の iframe `contentWindow.print()`）を使用していることを確認。
3. **全体 smoke（Linux 非退行）**
   - コマンド: `DISPLAY=:98 $AIDEV smoke`
   - 結果: **PASS**（exit 0、19/19 本すべて通過、`metrics.yml` 記録済み）

## 未検証・対象外

- 実物理プリンター紙出力、macOS（`T5.macos-scope`）、OS IME（`T5.ime-windows`）、実 IBM i ホスト接続は本 work の対象外。
