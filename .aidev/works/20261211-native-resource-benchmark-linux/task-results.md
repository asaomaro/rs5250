# タスク検証

## T1: Linux 全プロセスツリー資源の反復実測（`scripts/native-resource-benchmark-linux.py`）
- 実行: `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/native-resource-benchmark-linux.py --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`
- 条件: Linux `6.6.87.2-microsoft-standard-WSL2` (`x86_64`, 24 CPU), `target/debug/ts5250-desktop`, Node 無し PATH, Xvfb ソフトウェア描画（`LIBGL_ALWAYS_SOFTWARE=1`, `WEBKIT_DISABLE_DMABUF_RENDERER=1`）, `start_new_session=True`
- 全プロセスツリー構成（3 プロセス）: `ts5250-desktop` (1) + `WebKitWebProcess` (1) + `WebKitNetworkProcess` (1)
- 実測結果（exit 0、所要 44s）:
  - **`idle`（3 ラウンド）**:
    - `server_ready_ms`: `379 / 137 / 148 ms`（中央値 `148 ms`）
    - `ui_ready_ms`: `1443 / 1095 / 1089 ms`（中央値 `1095 ms`）
    - `after_idle_5s`: RSS `388040 / 387992 / 387156 kB`（最大 `388040 kB`）、PSS `227715 / 228002 / 227532 kB`（最大 `228002 kB`）、FD `94 / 98 / 98`、スレッド `49 / 49 / 49`、終了後残存プロセス `0`（全 3 ラウンド）
  - **`active`（2 ラウンド、5250 表示＋5250 SCS プリンター同時操作）**:
    - `during_active`: RSS `392732 / 393260 kB`（最大 `393260 kB`）、PSS `231345 / 231527 kB`（最大 `231527 kB`）、FD `94 / 94`、スレッド `47 / 47`
    - `after_logout`（2 秒静定）: RSS `393680 / 393824 kB`、PSS `232616 / 232811 kB`、FD `92 / 92`（親プロセス FD `41 → 39` へ回収）、全ホスト TCP EOF、終了後残存プロセス `0`
  - **`long-run`（2 ラウンド×5 サイクル×4 系統＝各ラウンド 20 セッション・計 40 セッション）**:
    - `baseline`: PSS `229250 / 228998 kB`、FD `92 / 92`
    - `cycle_1 → cycle_last (5)`: PSS `231866 → 232022 kB`（+156 kB）/ `231848 → 232213 kB`（+365 kB）、FD `92 → 92` / `92 → 92`（サイクル間 FD 増加 `0`）
    - `after_settle_5s`: RSS `394776 / 394124 kB`（最大 `394776 kB`）、PSS `233475 / 234499 kB`（最大 `234499 kB`）、FD `98 / 98`（ベースライン比 `+6`、`idle` 5 秒後と同等）、全ホスト TCP EOF、終了後残存プロセス `0`

## T2: 実運用条件・制約ドキュメント作成と無退行確認
- `docs/reference/native-resource-operations-linux.md` を作成し、T1 実測値（全ラウンド・中央値・最大値・回収後差分）・計測条件・Linux 運用目標・制約・未確認範囲（Windows WebView2・実 GPU・実機長時間運転）を記録
- `DISPLAY=:98 aidev smoke`: `smoke: pass (exit 0, 19 本)`

## T3: 進捗台帳更新（`T6.idle-linux`, `T6.active-linux`, `T6.long-run-linux`）と回帰確認
- T1・T2 横断 `cross` 点検（`CHECK ok`、`182ade7`）をコミット確定したうえで、前回スナップショットを `docs/migration/snapshots/before-20261212-t6-linux.json` に保存
- `docs/migration/progress.json` の `T6.idle-linux`・`T6.active-linux`・`T6.long-run-linux`（各 `1/6`・合計 `1/2`）のみを受入済みへ更新（`source_revision`: `182ade76a480d3299e2acaa46d580bc605532303`、`T6.*-windows` や他未検証経路は未変更）
- `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`: `OK 71.5% / full 50.0%`、12 tests OK
