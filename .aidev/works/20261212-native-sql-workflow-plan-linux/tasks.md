# Tasks: 20261212-native-sql-workflow-plan-linux

## 方針・順序
T1（`crates/hostserver/src/client/database/{workflow,plan}.rs` の公開ライブラリ API 実装と単体試験 + T1 独立 `taskcheck`）、T2（`hostserver_database_probe.rs`・`hostserver_database_probe/{workflow,plan}.rs`・`scripts/hostserver_database_contract.py`・`scripts/tests/test_hostserver_database_live.py`・`scripts/tests/test_hostserver_database_probe.py`・`docs/reference/native-hostserver-database.md` の実装と固定対向ループバック結合検証 + `cargo test` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検）、T3（独立最終 `review` 後に前回スナップショット保存と `T11.sql-workflow-api-linux` / `T11.sql-plan-api-linux` 進捗台帳更新）の 3 タスクで直列に実装・検証・commit/push する。

## 実装タスク
- [x] T1: `crates/hostserver/src/client/database/workflow.rs`（有界 CSV/TSV 取込パーサー、`execute_batch_insert`、`execute_sql_batch`）および `crates/hostserver/src/client/database/plan.rs`（`MonitorRecord`、`is_plan_cache_auth_failure`、`summarize_monitor_records`、`build_plan_detail`、`list_plan_cache`、`capture_self_plan`）を実装して `client::database` から再公開し、`cargo fmt -p ts5250-hostserver -- --check`・`cargo test -j 2 -p ts5250-hostserver --features client --lib --offline --locked`・T1 独立 `taskcheck` を完了する。
      対象: `crates/hostserver/src/client/database/mod.rs`, `crates/hostserver/src/client/database/workflow.rs`, `crates/hostserver/src/client/database/plan.rs`
      依存: なし
      AC: AC1, AC2
- [x] T2: `hostserver_database_probe` へ `workflow` / `plan` シナリオを追加し、`scripts/hostserver_database_contract.py`・`scripts/tests/test_hostserver_database_live.py`・`scripts/tests/test_hostserver_database_probe.py`・`docs/reference/native-hostserver-database.md` を同期、`cargo build -p ts5250-hostserver --features client --examples --offline --locked`・`cargo test -j 2 -p ts5250-hostserver --features client --all-targets --offline --locked`・`DISPLAY=:98 aidev smoke`・独立 `cross` 点検を完了する。
      対象: `crates/hostserver/examples/hostserver_database_probe.rs`, `crates/hostserver/examples/hostserver_database_probe/workflow.rs`, `crates/hostserver/examples/hostserver_database_probe/plan.rs`, `scripts/hostserver_database_contract.py`, `scripts/tests/test_hostserver_database_live.py`, `scripts/tests/test_hostserver_database_probe.py`, `docs/reference/native-hostserver-database.md`
      依存: T1
      AC: AC3, AC4
- [ ] T3: 独立最終 `review` を完了したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T11.sql-workflow-api-linux` および `T11.sql-plan-api-linux` を受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる。
      対象: `docs/migration/snapshots/before-20261212-sql-workflow-plan-linux.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T2
      AC: AC4

## 変更と検証の対応
- T1: `cargo fmt -p ts5250-hostserver -- --check` + `cargo test -j 2 -p ts5250-hostserver --features client --lib --offline --locked` + T1 独立 `taskcheck`
- T2: `cargo build -p ts5250-hostserver --features client --examples --offline --locked` + `cargo test -j 2 -p ts5250-hostserver --features client --all-targets --offline --locked` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
