# Test Result — `20261212-native-webview2-windows-batch`

- 対象 HEAD（分岐元）: `c7ba6bc`
- バイナリ SHA-256:
  - `ts5250-desktop.exe`: `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`
  - `ts5250-server.exe`: `f533c2b0ba0dba6189fdc0346026c0a2ccac26582fb5a58dbca93c1cb8ab9c8d`

## 受け入れ基準（AC）検証結果

| AC | 検証内容 | コマンド | 結果 |
|---|---|---|---|
| AC1 | 標準ライブラリ WebView2 CDP クライアント（`py -3 -I`） | `_StdlibWebSocket` 経由での下記全実 WebView2 実行 | PASS（外部パッケージ不要で全 CDP コマンド送受信・閉鎖） |
| AC2 | `T10.association-failure-windows`（`server` associated 6 試験 + 実 WebView2 `--associated-failure` 2 回連続） | Windows MSVC `cargo.exe test -p ts5250-server --test server associated` + `py -3 -I scripts\terminal-webview-smoke.py --associated-failure` × 2 | PASS (`6 passed`, 2 回連続全プロファイル通過) |
| AC3 | `T13.printer-hpt-windows`（実 WebView2 `--printer --printer-hpt` 2 回連続） | `py -3 -I scripts\terminal-webview-smoke.py --printer --printer-hpt` × 2 | PASS (2 回連続全プロファイル通過、`ts5250-report-1.prn` バイト一致・EOJ・切断/ログアウト消去) |
| AC4 | 非回帰・証跡・独立最終レビュー・台帳更新 | `DISPLAY=:98 aidev smoke` + 独立最終レビュー + `progress.json` 更新 | PASS（独立最終レビュー承認後に台帳更新） |

## 境界・未確認範囲
- 実 OS 保存ダイアログ取消（`T5.save-dialog-windows`）、実 OS 印刷ダイアログ取消（`T5.print-windows`）、実 OS クリップボード貼付け（`T5.clipboard-windows`）、実 IBM i ホスト接続、OS IME 入力（`T5.ime-windows`）は本 work の対象外とし、受入台帳にも加点しない。
- 秘密・資格情報・実機本文は一切記録していない。
