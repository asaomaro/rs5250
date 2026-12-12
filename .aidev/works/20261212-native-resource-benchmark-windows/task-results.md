# Task Results — `20261212-native-resource-benchmark-windows`

- 対象 HEAD（分岐元）: `0014c6d`
- 実行環境: native Windows 11 (`10.0.26300`, `AMD64`, 24 CPU), native Windows Python (`C:\Windows\py.exe -3`, Python 3.14.0), Microsoft Edge WebView2 Runtime, 既存 Vue.js ビルド資産 (`ui/dist`)
- バイナリ SHA-256 (`debug` プロファイル):
  - `ts5250-desktop.exe`: `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`
  - `ts5250-server.exe`: `9bebf2b2d7aba7e11694dbc44a7873c38554e13abe5ed19381b77df43f72b4bd`

## T1: Windows 全プロセスツリー計測ハーネス実装・反復実行（AC1〜AC4）
- `scripts/native-resource-benchmark-windows.py` を実装（Python 3 標準ライブラリ + Win32 `ctypes` のみ、Node なし PATH `C:\Windows\System32;C:\Windows`、既定 `--web-root ui/dist`）。
- 実行コマンド: `C:\Windows\py.exe -3 -I scripts\native-resource-benchmark-windows.py`
  - 終了コード: `0`（49s）
  - `idle`（3 ラウンド）: `server_ready_ms` 中央値 874 ms、`ui_ready_ms`（`vue-ui`）中央値 1,301 ms、5 秒待機後最大 Working Set 552,508 kB / Private Bytes 317,632 kB（親 8,752 kB）、全 7 プロセス（`ts5250-desktop.exe`×1 + `msedgewebview2.exe`×6）終了後残存 0、HTTP 閉鎖確認。
  - `active`（2 ラウンド: 5250 表示＋5250 SCS プリンター同時操作）: 操作中最大 Working Set 531,548 kB / Private Bytes 307,868 kB、切断・ログアウト後親ハンドル回収 `388→380`、全合成ホスト EOF、終了後残存 0。
  - `long-run`（2 ラウンド×5 サイクル×4 系統＝計 40 セッション）: サイクル 1→5 親ハンドル差 `0` / `-6`、5 秒静定後親ハンドル差 `-2` / `-3`、最大静定 Private Bytes 326,152 kB（親 11,188 kB）、全合成ホスト EOF、終了後残存 0。

## T2: 運用条件文書・証跡・台帳更新（AC5）
- `docs/reference/native-resource-operations-windows.md` を作成し、環境条件・全ラウンド実測表・運用目標・制約・未確認範囲を記録。
- 独立最終レビュー承認後に前回スナップショットを保存し、`docs/migration/progress.json` の `T6.idle-windows`, `T6.active-windows`, `T6.long-run-windows` を受入済みへ更新する。
