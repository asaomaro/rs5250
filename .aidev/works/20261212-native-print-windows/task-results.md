# Task Results: 20261212-native-print-windows

## T1: Windows 11 WebView2 実印刷プレビュー取消・フォーカス復帰・EOJ 非送信検証
- 変更ファイル:
  - `scripts/terminal-webview-smoke.py`:
    - `WebView2.__init__` で `self.debug_port` と `self._connect` を保持。
    - `find_webview2_print_preview(debug_port)` を追加し、`cancel_windows_print` で Windows 11 WebView2 の実印刷プレビュー（`edge://print/` CDP ターゲット）を検出して `Input.dispatchKeyEvent(Escape)` で取消＋ターゲット消滅を確認（従来の独立 Win32 印刷ウィンドウ検出はフォールバックとして温存）。
    - `verify_printer_artifacts`（Windows 分岐）で取消後の `#printer-print` フォーカス復帰に加え、`browser.key('Tab', 'Tab', 9)` による `#printer-written` へのフォーカス遷移を検証。
- 検証:
  - Windows 11 native Python (`C:\Windows\py.exe -3 -I scripts\terminal-webview-smoke.py --binary "$env:TEMP\rs5250-win-target\debug\ts5250-desktop.exe" --account-server "$env:TEMP\rs5250-win-target\debug\ts5250-server.exe" --web-root web --printer --printer-io`): exit 0（2 ラウンド連続合格: `engine: "webview2"`, `node_tools_removed_from_path: true`, `printer_preview: true`, `printer_confirmation_escape_and_focus: true`, `printer_confirmation_wire: true`, `printer_disconnect: true`, `printer_file_saved: true`, `printer_dialog_cancelled: true`）
  - 既存 Vue UI 整合: `ui/src/components/PrinterPane.vue:307-311` が同一の `nativeFrameEl.value?.contentWindow?.print()` 経路であることを確認済み。
