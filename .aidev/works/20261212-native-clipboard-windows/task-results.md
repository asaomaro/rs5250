# Task Results — `20261212-native-clipboard-windows`

- 対象 HEAD（分岐元）: `68159e0`
- 実行環境: native Windows 11 x86_64 MSVC, native Windows Python (`C:\Windows\py.exe -3 -I`, Python 3.14.0), Microsoft Edge WebView2 Runtime, 既存 Vue.js ビルド資産 (`ui/dist/` / `VtPane.vue`)
- `ts5250-desktop.exe` SHA-256: `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`

## T1: Windows 実 OS クリップボード VT 貼付け検証（AC1〜AC3）
- `scripts/native-clipboard-windows.py` を作成（Python 3 標準ライブラリ + Win32 `ctypes` のみ、既存クリップボード退避/復元、JS へ本文非渡しのまま `SetClipboardData(CF_UNICODETEXT)` 経由、Node なし PATH `C:\Windows\System32;C:\Windows`、既存 Vue `VtPane.vue` の VT 貼付けショートカット `Ctrl+Shift+V` + `commands: ["paste"]`）。
- 実行コマンド: `C:\Windows\py.exe -3 -I scripts\native-clipboard-windows.py`
  - 終了コード: `0`（2 ラウンド連続通過）
  - Round 1 & Round 2 ともに以下すべて `true`:
    - `no_node_path: true`, `vue_vt_pane: true`
    - `win32_os_clipboard_bracketed_paste: true`（合成 VT ホストが `ESC[200~WinClip-2026-PasteOK-R<1|2>ESC[201~` を受信）
    - `reserved_keys_arrow_up_and_enter: true`（`ArrowUp` → `ESC[A`、`Enter` → `\r` 受信）
    - `clean_exit_and_eof: true`（タブ閉鎖・`CTRL_BREAK_EVENT` 終了コード 0・HTTP 閉鎖・VT ホスト EOF）

## T2: 非回帰・証跡・台帳更新（AC4）
- `DISPLAY=:98 aidev smoke` 非回帰通過および独立最終レビュー承認後に前回スナップショットを保存し、`docs/migration/progress.json` の `T5.clipboard-windows` を受入済みへ更新する。
