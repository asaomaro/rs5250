# Research: Windows実OS印刷ダイアログ取消（T5.print-windows）

## 実測による原因特定（Windows 11 + WebView2）

1. 既存の `scripts/terminal-webview-smoke.py`（L1337–L1371）の `cancel_windows_print` は、`windows_owned_windows(child.pid)` で新しいトップレベル Win32 ウィンドウ（タイトル `Print` / `Print Preview` / `印刷` / `印刷プレビュー`）の出現を待ち、`WM_CLOSE` を送って閉じる設計だった。
2. 実際に Windows 11 上の `ts5250-desktop.exe`（WebView2）で CSP 準拠の `/assets/app.js` から `iframe.contentWindow.print()` を呼び出して実測した結果:
   - 新規トップレベル Win32 ウィンドウは **生成されない**（`NEW_TOP_WINDOWS: []`）。
   - 代わりに、主ウィンドウの子ウィンドウとして `Chrome_RenderWidgetHostHWND` が 1 つ追加され、CDP `/json/list` に実印刷プレビューページ `('page', 'edge://print/', ...)` とプレビュー PDF iframe `('iframe', 'chrome-untrusted://print/.../0/print.pdf', ...)` が出現する。
   - この間、呼び出し元の `iframe.contentWindow.print()` はモーダルにブロックし続ける。
3. 出現した `edge://print/` ターゲットの `webSocketDebuggerUrl` へ CDP 接続し、`Input.dispatchKeyEvent` で `Escape`（`rawKeyDown` + `keyUp`, `vk=27`）を送出した結果:
   - `edge://print/` ターゲットが即座に消滅（`PRINT_CLOSED: True`）。
   - 呼び出し元の `iframe.contentWindow.print()` のブロックが解除され、`beforeprint` → `afterprint` → `after_call` の順にイベントが発火した。
   - フォーカスが印刷起動ボタンへそのまま復帰した（`document.activeElement.id === "p"`）。
4. 既存 Vue UI（`ui/src/components/PrinterPane.vue:307-311`）も `isNativePrinter.value` の場合に `nativeFrameEl.value?.contentWindow?.print()` を呼ぶ同一の iframe 印刷経路であり、`web/assets/printer.js:303`（`frame.contentWindow.print()`）と完全に同じ WebView2 印刷挙動を通る。
