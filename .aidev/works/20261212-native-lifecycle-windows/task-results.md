# Task Results — `20261212-native-lifecycle-windows`

- 対象 HEAD（分岐元）: `1258606`
- 実行環境: native Windows 11 x86_64 MSVC, native Windows Python (`C:\Windows\py.exe -3`, Python 3.14.0), Microsoft Edge WebView2 Runtime, 既存 Vue.js ビルド資産 (`ui/dist`)
- バイナリ SHA-256:
  - `ts5250-desktop.exe`: `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`
  - `ts5250-server.exe`: `f533c2b0ba0dba6189fdc0346026c0a2ccac26582fb5a58dbca93c1cb8ab9c8d`

## T1: Windows ライフサイクル結合検証スクリプト実装・2 ラウンド実行（AC1〜AC4）
- `scripts/native-lifecycle-windows.py` を作成（Python 3 標準ライブラリのみ、既定 `--web-root ui/dist`、Node なし PATH `C:\Windows\System32;C:\Windows`）。
- 実行コマンド: `C:\Windows\py.exe -3 -I scripts\native-lifecycle-windows.py`
  - 終了コード: `0`（17s、2 ラウンド連続通過）
  - Round 1 & Round 2 ともに以下すべて `true`:
    - `no_node_path: true`, `vue_ui: true`
    - `active_terminal_normal_exit: true`（5250 接続中の `CTRL_BREAK_EVENT` 通常終了・終了コード 0・待受け閉鎖・ホスト EOF）
    - `duplicate_launch_storage_busy: true`（2 台目 `settings.lock` 競合による `status-visible` / サーバー未起動・1 台目 `/healthz` と 5250 端末継続）
    - `crash_save_preserved_and_reopened: true`（クラッシュ直前保存 + `TerminateProcess` 強制終了後の両設定復元）
    - `post_crash_5250_aid_wire: true`（再起動後の `secondary` 接続・`commit_draft` `AB`/`XY` + Enter `0xF1` 往復）
    - `abnormal_startup_recovered: true`（`early-exit`・`missing-assets` の安全な停止）

## T2: 証跡・独立最終レビュー・台帳更新（AC5）
- 独立最終レビュー承認後に前回スナップショットを保存し、`docs/migration/progress.json` の `T5.lifecycle-windows` を受入済みへ更新する。
