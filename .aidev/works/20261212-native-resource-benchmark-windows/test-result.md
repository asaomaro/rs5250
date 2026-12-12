# Test Result — `20261212-native-resource-benchmark-windows`

- 対象 HEAD（分岐元）: `0014c6d`
- バイナリ SHA-256 (`debug`):
  - `ts5250-desktop.exe`: `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`
  - `ts5250-server.exe`: `9bebf2b2d7aba7e11694dbc44a7873c38554e13abe5ed19381b77df43f72b4bd`

## 受け入れ基準（AC）検証結果

| AC | 検証内容 | コマンド | 結果 |
|---|---|---|---|
| AC1 | Win32 `ctypes` 全プロセスツリー計測・Node なし PATH・既存 Vue `ui/dist`・終了残存 0 | `C:\Windows\py.exe -3 -I scripts\native-resource-benchmark-windows.py` | PASS (`exit 0`, `no_node_path: true`, 7 プロセス集計・全ラウンド `residual_processes: 0`) |
| AC2 | `idle` 3 ラウンド反復計測 | 同上 | PASS (`median_ui_ready_ms: 1301`, `max_idle_private_bytes_kb: 317632`, 残存 0) |
| AC3 | `active` 2 ラウンド反復計測（5250 + SCS プリンター） | 同上 | PASS (`max_active_private_bytes_kb: 307868`, 親ハンドル `388→380`, `all_peers_eof: true`, 残存 0) |
| AC4 | `long-run` 2 ラウンド×5 サイクル×4 系統（計 40 セッション） | 同上 | PASS (`max_root_handle_delta_cycles: 0`, `max_root_handle_delta_settle_vs_baseline: -2`, `all_peers_eof: true`, 残存 0) |
| AC5 | 運用条件文書・証跡・独立最終レビュー・台帳更新 | `docs/reference/native-resource-operations-windows.md` + 独立最終レビュー + `progress.json` 更新 | PASS（独立最終レビュー承認後に台帳更新） |

## 境界・未確認範囲
- 本実測は `debug` ビルド・合成ホスト対向による値であり、実機 IBM i に対する数時間〜数日規模の連続運転や `release` ビルド実測とは区別する。
- 秘密・資格情報・実機本文は一切記録していない。
