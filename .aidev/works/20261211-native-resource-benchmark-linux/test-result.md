# テスト結果: 20261211-native-resource-benchmark-linux

## 対象
- ブランチ: `feature/native-resource-benchmark-linux`
- 対象 HEAD: `70819fd`（進捗台帳 `source_revision`: `182ade76a480d3299e2acaa46d580bc605532303`）
- 変更範囲: `scripts/native-resource-benchmark-linux.py`, `docs/reference/native-resource-operations-linux.md`, `docs/migration/{progress.json,progress.md,snapshots/before-20261212-t6-linux.json}`
- 未変更: `crates/`・`web/`・`ui/`、`AGENTS.md`、`.aidev/requests/20261205-web-reuse-audit.md`

## 実行結果
1. Linux 全プロセスツリー反復計測（Node 無し PATH・専用 Xvfb・`start_new_session=True`）:
   - `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/native-resource-benchmark-linux.py --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`
   - 結果: exit 0（所要 44s、3 プロセス `ts5250-desktop` + `WebKitWebProcess` + `WebKitNetworkProcess`）
   - `idle`（3 ラウンド）: `ui_ready_ms` 中央値 `1095 ms`、5 秒待機後最大 RSS `388,040 kB` / 最大 PSS `228,002 kB`、終了後残存 `0`
   - `active`（2 ラウンド）: 操作中最大 RSS `393,260 kB` / 最大 PSS `231,527 kB`、ログアウト後 FD `94 → 92` 回収、全ホスト TCP EOF、終了後残存 `0`
   - `long-run`（2 ラウンド×5 サイクル×4 系統＝各 20 セッション・計 40 セッション）: サイクル 1→5 FD 増 `0`・PSS 増 `+156〜+365 kB`、5 秒静定後最大 PSS `234,499 kB`、FD 差 `+6`（`idle` 5 秒後と同等）、全ホスト TCP EOF、終了後残存 `0`
2. 進捗台帳の生成・検査・回帰テスト:
   - `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
   - 結果: `OK 71.5% / full 50.0%`（`T6.idle-linux`・`T6.active-linux`・`T6.long-run-linux` 各 `1/6` 計 `1/2` のみ受入済みへ更新、前回スナップショット `docs/migration/snapshots/before-20261212-t6-linux.json` 保存）、12 tests OK
3. 全体 smoke（専用 Xvfb `DISPLAY=:98`）:
   - `DISPLAY=:98 aidev smoke`
   - 結果: `smoke: pass (exit 0, 19 本)`

## 未検証の穴（明示）
- Windows（WebView2）での反復計測（`T6.idle-windows`, `T6.active-windows`, `T6.long-run-windows` は `remaining` のまま保持）
- `release` ビルドおよび実 GPU（DRI3/Wayland）環境での計測
- 実機 IBM i に対する数時間〜数日規模の長時間連続運転
