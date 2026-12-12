# Test Result — `20261212-native-lifecycle-windows`

- 対象 HEAD（分岐元）: `1258606`
- バイナリ SHA-256:
  - `ts5250-desktop.exe`: `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`
  - `ts5250-server.exe`: `f533c2b0ba0dba6189fdc0346026c0a2ccac26582fb5a58dbca93c1cb8ab9c8d`

## 受け入れ基準（AC）検証結果

| AC | 検証内容 | コマンド | 結果 |
|---|---|---|---|
| AC1 | 5250 接続中の通常終了（`CTRL_BREAK_EVENT`→0、待受け閉鎖、ホスト EOF） | `C:\Windows\py.exe -3 -I scripts\native-lifecycle-windows.py` | PASS (`active_terminal_normal_exit: true`, `vue_ui: true`, `no_node_path: true`) |
| AC2 | 二重起動 `settings.lock` 排他と 1 台目継続 | 同上 | PASS (`duplicate_launch_storage_busy: true`) |
| AC3 | クラッシュ直前保存・`TerminateProcess` 強制終了・再起動復元・新規 5250 AID | 同上 | PASS (`crash_save_preserved_and_reopened: true`, `post_crash_5250_aid_wire: true`) |
| AC4 | 異常起動（`early-exit`/`missing-assets`）・2 ラウンド連続通過 | 同上 | PASS (`abnormal_startup_recovered: true`, Round 1 & Round 2 連続 `exit 0`) |
| AC5 | 証跡・独立最終レビュー・台帳更新 | 本ファイル + 独立最終レビュー + `progress.json` 更新 | PASS（独立最終レビュー承認後に台帳更新） |

## 境界・未確認範囲
- OS 再起動や電源断レベルのファイルシステム障害、および実 IBM i ホスト接続は本検証の対象外である。
- 秘密・資格情報・実機本文は一切記録していない。
