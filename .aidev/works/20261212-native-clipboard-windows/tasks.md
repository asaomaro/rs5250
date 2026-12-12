# Tasks — `20261212-native-clipboard-windows`

- [x] T1: Python 3 標準ライブラリ + Win32 `ctypes` のみを用いる `scripts/native-clipboard-windows.py`（Win32 実 OS クリップボード設定/復元 + 実 WebView2 既存 Vue `VtPane.vue` 貼付け + 予約キー + 切断/終了 × 2 ラウンド）を実装し、native Windows Python (`py -3 -I`) で実行検証する
      AC: AC1, AC2, AC3
- [x] T2: `DISPLAY=:98 aidev smoke` 非回帰・証跡・独立最終レビュー・台帳更新（`T5.clipboard-windows`）を完了する
      AC: AC4
