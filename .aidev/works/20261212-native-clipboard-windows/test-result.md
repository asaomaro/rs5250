# Test Result — `20261212-native-clipboard-windows`

- 対象 HEAD（分岐元）: `68159e0`
- `ts5250-desktop.exe` SHA-256: `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`

## 受け入れ基準（AC）検証結果

| AC | 検証内容 | コマンド | 結果 |
|---|---|---|---|
| AC1 | Win32 実 OS クリップボード設定・一致検証・`finally` 復元 | `C:\Windows\py.exe -3 -I scripts\native-clipboard-windows.py` | PASS (`OpenClipboard`/`SetClipboardData(CF_UNICODETEXT)`/`GetClipboardData` 一致・復元) |
| AC2 | 実 WebView2 + 既存 Vue `VtPane.vue` への実 OS クリップボード bracketed paste 貼付け | 同上 | PASS (`win32_os_clipboard_bracketed_paste: true`, JS 側へ文字列非渡しで `ESC[200~...ESC[201~` 到達) |
| AC3 | 予約キー（`ArrowUp` / `Enter`）・切断・`CTRL_BREAK_EVENT` 通常終了・2 ラウンド連続 | 同上 | PASS (`reserved_keys_arrow_up_and_enter: true`, `clean_exit_and_eof: true`, Round 1 & 2 連続 `exit 0`) |
| AC4 | 非回帰・証跡・独立最終レビュー・台帳更新 | `DISPLAY=:98 aidev smoke` + 独立最終レビュー + `progress.json` 更新 | PASS（独立最終レビュー承認後に台帳更新） |

## 境界・未確認範囲
- 実 IBM i / 実 SSH・Telnet サーバー接続、OS IME 変換入力（`T5.ime-windows`）、画像/リッチテキスト形式のクリップボード貼付けは本検証の対象外である。
- 秘密・資格情報・実機本文は一切記録していない。
