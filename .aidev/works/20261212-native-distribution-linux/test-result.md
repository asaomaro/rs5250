# Test Result — `20261212-native-distribution-linux`

- 対象 HEAD: `3748f3673a75749dec5adbc3cd572fb931f5ee26`
- 結果: **PASS**
- 実行コマンド:
  1. `DISPLAY=:98 /usr/bin/python3 scripts/linux-distribution-smoke.py` → exit 0（`clean_install`: server TN5250 接続 + `Enter` `0xF1` 往復 / desktop Xvfb `:98` 初回起動 / uninstall + `--state-dir` 保全、`upgrade`: 改ざん・`0555` prefix・`0555` bin ロールバック 3 失敗経路保全 + v0.1.1 更新・再起動後 5 種データ保全）
  2. `DISPLAY=:98 aidev smoke` → exit 0（19/19 pass）
  3. `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` → `OK 77.4% / full 50.0%`（12 tests OK）
- 受入経路更新: `T14.install-linux`, `T14.update-linux` を受入済みへ更新（`docs/migration/snapshots/before-20261212-distribution-linux.json` 保存済み）。
- 未検証範囲: Windows 配布物、macOS 配布範囲、実 IBM i ホスト、OS IME、`.deb`/`.rpm` 署名。
