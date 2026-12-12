# Decisions: 20261212-native-print-windows

## D1: Windows 11 WebView2 の印刷プレビュー取消は `edge://print/` CDP ターゲットへの `Escape` で検証する
- **判断**: `scripts/terminal-webview-smoke.py` の `cancel_windows_print` で、Windows 11 WebView2 が開く実印刷プレビュー（`edge://print/` CDP ターゲット）を検出し、`Input.dispatchKeyEvent(Escape)` で取消してターゲット消滅と `print()` アンブロックを確認する。従来の独立 Win32 印刷ウィンドウ検出はフォールバックとして温存する。
- **理由**: 実測により Windows 11 WebView2 はトップレベル Win32 ウィンドウではなく主ウィンドウ内の `edge://print/` 印刷プレビューダイアログを開くことが判明したため。製品コードの改造やモックなしで実 OS 印刷プレビューの起動・取消・フォーカス復帰・EOJ 非送信を正確に検証できる。
