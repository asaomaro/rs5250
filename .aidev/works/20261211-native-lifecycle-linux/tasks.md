# タスク: Linux 実デスクトップの寿命・二重起動・クラッシュ後復元の一連検証

## 方針・順序
Linux 実デスクトップの寿命統合検証スクリプト実装・2 ラウンド連続検証・無退行確認（T1）を実施し、独立 `cross` 点検と証拠コミットを確定したうえで進捗台帳 `T5.lifecycle-linux` を更新する（T2）。製品コードの権限・状態遷移を変更する場合はそのタスクで taskcheck を実施する。

## 実装タスク
- [x] T1: `scripts/native-lifecycle-linux.py` を新設し、Node 無し PATH・専用 Xvfb・ラウンド別一時 `--state-dir` で全 4 フェーズ（実端末接続中の `SIGTERM` 通常終了、同一 `--state-dir` 二重起動の `settings.lock`/`StorageBusy` 排他、クラッシュ直前新規保存＋`SIGKILL`＋再起動復元・新規 5250 接続/AID、サーバー異常起動 `early-exit`/`missing-assets`）を 2 ラウンド連続検証し、既存 `aidev smoke`（19 本）と Vue 44 本テストの無退行も確認する。
      対象: `scripts/native-lifecycle-linux.py`
      依存: なし
      AC: AC1, AC2, AC3, AC4
- [x] T2: T1 の実装・検証・独立 `cross` 点検をコミット確定したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T5.lifecycle-linux` のみを受入済みへ更新し、`migration-progress.py --write` / `--check`・`test_migration_progress.py`・`aidev smoke` を通過させる（`T5.lifecycle-windows` や他未検証経路は未変更）。
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/before-20261211-lifecycle-linux.json`
      依存: T1
      AC: AC4, AC5

## 変更と検証の対応
- T1: `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/native-lifecycle-linux.py --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`（内部で Node 無し PATH を構成し 2 ラウンド連続実行）+ `DISPLAY=:98 aidev smoke` + `PATH=/no-node-runtime <Bun> test ui/test/`
- T2: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` + `DISPLAY=:98 aidev smoke`
