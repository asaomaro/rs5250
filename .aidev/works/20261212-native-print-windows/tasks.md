# Tasks: Windows実OS印刷ダイアログ取消（T5.print-windows）

- [x] T1: `scripts/terminal-webview-smoke.py` の `WebView2`・`cancel_windows_print`・`verify_printer_artifacts` を更新し、Windows 11 WebView2 実印刷プレビュー（`edge://print/`）の検出・`Escape` 取消・フォーカス復帰（`#printer-print` → `Tab` → `#printer-written`）・EOJ 非送信を連続 2 ラウンド検証する
      対象: `scripts/terminal-webview-smoke.py`
      壊れ得る操作: Windows `--printer --printer-hpt` / `--associated-failure`、Linux WebKitGTK `--printer --printer-io`
      確認: Windows 11 `py -3 -I scripts\terminal-webview-smoke.py --printer --printer-io`（2 ラウンド連続合格）、`DISPLAY=:98 aidev smoke`
      AC: AC1, AC2, AC3, AC4, AC5
