# タスク: Linux 全プロセスツリー資源の反復計測と実運用条件記録

## 方針・順序
Linux 全プロセスツリー資源計測スクリプトの実装と 3 シナリオ反復実測（T1）、実測結果に基づく運用条件・制約ドキュメント作成と無退行確認（T2）、T1・T2 横断 `cross` 点検後の進捗台帳 `T6.{idle,active,long-run}-linux` 更新（T3）の 3 タスクで直列に実装・検証・commit/push する。

## 実装タスク
- [x] T1: `scripts/native-resource-benchmark-linux.py` を新設し、Node 無し PATH・専用 Xvfb・`start_new_session=True`・ラウンド別一時 `--state-dir` 上で `idle`（3 ラウンド）・`active`（2 ラウンド）・`long-run`（2 ラウンド×5 サイクル×4 系統＝各ラウンド 20 セッション・計 40 セッション）の全プロセスツリー資源（RSS/PSS・FD・スレッド・起動時間）および終了後残存プロセス 0（`(pid, starttime)`＋`pgrp` 検査）を反復実測する。
      対象: `scripts/native-resource-benchmark-linux.py`
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2: T1 の反復実測値から `docs/reference/native-resource-operations-linux.md` を作成し、計測条件・反復値（全ラウンド・中央値・最大値・回収後差分）・運用目標・制約・未計測範囲（Windows・GPU・実機）を記録し、`DISPLAY=:98 aidev smoke`（19 本）の無退行を確認する。
      対象: `docs/reference/native-resource-operations-linux.md`
      依存: T1
      AC: AC4
- [x] T3: T1・T2 の実装・計測・文書化・独立 `cross` 点検をコミット確定したうえで、`docs/migration/policy.md` に従い前回スナップショット `docs/migration/snapshots/before-20261212-t6-linux.json` を保存して `docs/migration/progress.json` の `T6.idle-linux`・`T6.active-linux`・`T6.long-run-linux` のみを受入済みへ更新し、`migration-progress.py --write` / `--check`・`test_migration_progress.py`・`DISPLAY=:98 aidev smoke` を通過させる（`T6.*-windows` や他未検証経路は未変更）。
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/before-20261212-t6-linux.json`
      依存: T2
      AC: AC4, AC5

## 変更と検証の対応
- T1: `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/native-resource-benchmark-linux.py --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`（内部で Node 無し PATH、`idle` 3 回・`active` 2 回・`long-run` 2 回）
- T2: `DISPLAY=:98 aidev smoke` + T1・T2 横断 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` + `DISPLAY=:98 aidev smoke`
