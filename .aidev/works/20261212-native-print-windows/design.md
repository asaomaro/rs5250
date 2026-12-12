# Design: Windows実OS印刷ダイアログ取消（T5.print-windows）

## 0. 依拠する既存の事実と対象 AC

- 既存の `scripts/terminal-webview-smoke.py`（`check()` L1924–L2055・`main()` L2155）は、`--printer --printer-io` 実行時に子プロセス `ts5250-desktop.exe` の環境 `PATH` を `%SYSTEMROOT%\System32` のみに絞り（`node`/`npm`/`npx` 不在を事前検証）、合成 TN5250 プリンターホストを起動し、既定で 2 ラウンド連続（`range(2)`）で `verify_printer` → `verify_printer_artifacts`（L1374–L1436）を実行して `printer_dialog_cancelled: True`・`host_events.empty()`（EOJ 非送信）・後続の明示的出力判定（`#printer-written` → ホストへの判定電文到達）を検証する。
- 既存 `WebView2.__init__(self, debug_port, origin)`（`scripts/terminal-webview-smoke.py:643-648`）は内部ローカル変数 `connect`（`websocket.create_connection`、未導入環境では同ファイル内 `_StdlibWebSocket`）を生成して主ページへ接続するが、`debug_port` と `connect` をインスタンス属性へ保持していなかった。
- 製品側の印刷呼出しは `web/assets/printer.js:303`（`frame.contentWindow.print()`）および既存 Vue UI `ui/src/components/PrinterPane.vue:309`（`nativeFrameEl.value?.contentWindow?.print()`）で共通の iframe `contentWindow.print()` を使用しており、製品バイナリへの変更は不要。
- 対象要件（`requirements.md`）:
  - AC1: Windows 11 WebView2（Node.js 非依存 PATH）上で `#printer-print` 操作により実印刷プレビュー（`edge://print/`）が開く。
  - AC2: `edge://print/` へ `Escape` 送出により印刷プレビューが閉じて `print()` のブロックが解除される。
  - AC3: 印刷取消後にフォーカスが `#printer-print` へ復帰し、`Tab` で `#printer-written` へ遷移できる。
  - AC4: 印刷起動・取消間で合成 TN5250 プリンターホストへ EOJ が送信されず（`host_events.empty()`）、後続の明示的出力判定で初めてホストへ届く。
  - AC5: Windows 11 上で `scripts/terminal-webview-smoke.py --printer --printer-io` が連続 2 ラウンド合格し、既存 Vue UI の印刷経路との整合性および Linux `DISPLAY=:98 aidev smoke` が通過する。

## 1. 変更設計（`scripts/terminal-webview-smoke.py`）

1. **`WebView2.__init__`（L643–L648）**:
   - `self.debug_port = debug_port` および `self._connect = connect`（既存のローカル接続ファクトリ）をインスタンス属性へ保持する。
2. **`find_webview2_print_preview(debug_port)` ヘルパー**:
   - `http://127.0.0.1:{debug_port}/json/list` を問い合わせ、`type == "page"` かつ `url.startswith("edge://print")` かつ `webSocketDebuggerUrl` を持つターゲット URL を返す（未検出時は `None`）。
3. **`cancel_windows_print(browser, child)`（L1337–L1371）**:
   - バックグラウンドスレッドで以下を待機・実行する:
     - `find_dialog()` はまず `find_webview2_print_preview(browser.debug_port)` を確認し、見つかった場合は `('edge-print', ws_url)` を返す。見つからない場合は従来の `windows_owned_windows(child.pid)` で独立 Win32 印刷ウィンドウを探し、1 件一致なら `('win32', hwnd)`、いずれも未検出なら `None` を返す。
     - `('edge-print', ws_url)` の場合:
       1. `browser._connect(ws_url)` で `edge://print/` CDP ターゲットへ接続する。
       2. 印刷プレビューの初期化完了を短時間（0.3s）待ってから、CDP JSON-RPC（`{"id": 1, "method": "Input.dispatchKeyEvent", "params": {"type": "rawKeyDown", "key": "Escape", "code": "Escape", "windowsVirtualKeyCode": 27, "nativeVirtualKeyCode": 27}}` および同 `id: 2, type: "keyUp"`）を送出し、ソケットを閉じる（取消完了はターゲット消滅で判定するため CDP 応答待ちは不要）。
       3. `eventually(lambda: find_webview2_print_preview(browser.debug_port) is None)` で `edge://print/` ターゲットの完全消滅を確認し、`cancelled.put('closed')` を通知する。
     - `('win32', hwnd)` の場合: 既存の `WM_CLOSE` + 非表示確認フォールバックを実行する。
   - メインスレッドでは従来どおり `browser.click_rect('#printer-print')` を実行し、`event(cancelled, 'closed')` で取消完了を待つ。
4. **`verify_printer_artifacts`（L1416–L1419）**:
   - Windows 側の `cancel_windows_print(browser, child)` 後に:
     - `eventually(lambda: browser.evaluate("document.activeElement.id === 'printer-print'"))`（`#printer-print` へのフォーカス復帰確認）
     - `browser.key('Tab')`
     - `eventually(lambda: browser.evaluate("document.activeElement.id === 'printer-written'"))`（続くキーボード操作で `#printer-written` へ遷移できることの確認）
   - 続く L1435 の `assert host_events.empty()` で EOJ 非送信を確認し、呼び出し元 `verify_printer` の後続ステップで明示的出力判定（`#printer-written`）がホストへ届くことを確認する。

## 2. 検証計画

- Windows 11 native Python（`py -3 -I`）から以下を実行し、2 ラウンド連続で `printer_dialog_cancelled: true`・`node_tools_removed_from_path: true`・`printer_confirmation_wire: true` が得られることを確認する（Node.js 非依存 PATH はスクリプト内 `check()` が設定・検証する）:
  - `C:\Windows\py.exe -3 -I scripts\terminal-webview-smoke.py --binary "$env:TEMP\rs5250-win-target\debug\ts5250-desktop.exe" --account-server "$env:TEMP\rs5250-win-target\debug\ts5250-server.exe" --web-root web --printer --printer-io`
- 既存 Vue UI 整合確認: `ui/src/components/PrinterPane.vue:307-311` が同一の `contentWindow?.print()` 経路であることを確認済み（`research.md` 記録）。
- Linux 非退行: `DISPLAY=:98 aidev smoke` を実行し、全項目通過（exit 0）を確認する。

## 3. AC トレーサビリティ

- AC1 → §1 `find_webview2_print_preview` + `cancel_windows_print` の `edge://print/` 検出
- AC2 → §1 `cancel_windows_print` の `Escape` 送出＋`edge://print/` 消滅確認＋`click_rect` アンブロック
- AC3 → §1 `verify_printer_artifacts` の `document.activeElement.id === 'printer-print'` および `Tab` → `'printer-written'`
- AC4 → §1 `verify_printer_artifacts` L1435 `host_events.empty()` + `verify_printer` 後続の明示的出力判定
- AC5 → §2 Windows 11 連続 2 ラウンド実行 + Vue `PrinterPane.vue` 経路整合確認 + `DISPLAY=:98 aidev smoke`
