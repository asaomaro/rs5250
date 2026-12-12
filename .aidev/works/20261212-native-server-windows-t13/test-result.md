# Test Result — `20261212-native-server-windows-t13`

- 対象 HEAD（分岐元）: `798f3d9`

## 受け入れ基準（AC）検証結果

| AC | 検証内容 | コマンド | 結果 |
|---|---|---|---|
| AC1 | `T13.auto-pdf-windows`（非上書き有効 PDF・EOJ・管理者境界・個人スコープ分離） | Windows MSVC `cargo.exe test -p ts5250-server --test auto_pdf --offline --locked` | PASS (`2 passed; 0 failed`) |
| AC2 | `T13.cli-tui-windows`（TN5250 接続/描画/秘匿/入力/Ctrl-Q・TLS・`CTRL_BREAK_EVENT`/EOF/BrokenPipe/ホスト切断） | Windows MSVC `cargo.exe test -p ts5250-server --test tui --offline --locked` | PASS (`4 passed; 0 failed`, 警告 0) |
| AC3 | `T13.auto-print-windows`（Win32 `winspool.drv` 単体試験 + Windows 結合試験 3 件） | Windows MSVC `cargo.exe test -p ts5250-server --lib --test auto_print_windows --offline --locked` | PASS (`lib 65 passed`, `auto_print_windows 3 passed`, 警告 0) |
| AC4 | Linux 非回帰・両 OS ビルド整合・smoke | Linux `cargo test -j 2 -p ts5250-server --offline --locked` + `DISPLAY=:98 aidev smoke` | PASS (`lib 67 + 全統合 passed`, `aidev smoke 19 本 pass`) |
| AC5 | 証跡・独立最終レビュー・台帳更新 | 本ファイル + 独立最終レビュー + `progress.json` 更新 | PASS（独立最終レビュー承認後に台帳更新） |

## 境界・未確認範囲
- 物理プリンター（実紙出力）や実 IBM i ホストへの接続は本試験の対象外である。
- 秘密・資格情報・実機本文は一切記録していない。
