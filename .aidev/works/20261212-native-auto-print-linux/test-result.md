# Test Result — `20261212-native-auto-print-linux`

- 対象 HEAD: `0685ad40f0fb1530890afd557b61fbe4bd431c3e`
- 結果: **PASS**
- 実行コマンド:
  1. `cargo fmt -p ts5250-server -- --check` → exit 0
  2. `cargo test -j 2 -p ts5250-server --offline --locked` → exit 0（`auto_print` 3/3 + 既存全テスト pass）
  3. `DISPLAY=:98 aidev smoke` → exit 0（19/19 pass）
  4. `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` → pass（12 tests OK）
- 受入経路更新: `T13.auto-print-linux` を受入済みへ更新（`docs/migration/snapshots/before-20261212-auto-print-linux.json` 保存済み）。
- 未検証範囲: Windows OS プリンター自動印刷 (`T13.auto-print-windows`)、実 CUPS サーバー・物理プリンター、実 IBM i ホスト。
