# Task Results: 20261213-native-sql-workflow-plan-live

## T1 (`execute.rs` + `execute_tests.rs` + `plan.rs` + 両 OS 実機 PUB400 2 ラウンド検証)
- **実装内容**:
  - `crates/hostserver/src/client/database/execute.rs`: `inspect_diagnostics` で IBM i `QZDASOINIT` の SQL リターンコードクラス `1`（`matches!(diagnostics.error_class(), 1 | 7)`）を警告／`SqlRejected` として分類。
  - `crates/hostserver/src/client/database/execute_tests.rs`: `sql_class_1_positive_warning_is_accepted_on_change`（`+7905/01567`）と `sql_class_1_negative_error_is_classified_as_sql_rejected`（`-443/38501`）を追加。
  - `crates/hostserver/examples/hostserver_database_probe/plan.rs`: `CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', 'TS5250PLN', 5, 'RUNTIME')` へ引数順を是正。
- **検証結果**:
  - `cargo test -p ts5250-hostserver --features client --all-targets --offline --locked`: 全件 PASS（新設 `sql_class_1` 2 件含む）
  - Linux x86_64 実機 PUB400（`hostserver-database-live.py --security plaintext --env-prefix PUB400 --repeat 2`）:
    - `workflow`: `2/2 ok: true` (`sql_operations: 4`, `parsed_rows: 2`, `committed_rows: 2`, `batch_completed: 2`, `statement_closed: true`, `table_dropped: true`)
    - `plan`: `2/2 ok: true` (`sql_operations: 1`, `availability: "unavailable"`, `exit_code: 0`)
  - Windows 11 x86_64 実機 PUB400（`hostserver_database_probe.exe` 再ビルド後、`C:\Windows\py.exe -3 -I scripts\hostserver-database-live.py --security plaintext --env-prefix PUB400 --repeat 2`）:
    - `workflow`: `2/2 ok: true` (`sql_operations: 4`, `parsed_rows: 2`, `committed_rows: 2`, `batch_completed: 2`, `statement_closed: true`, `table_dropped: true`)
    - `plan`: `2/2 ok: true` (`sql_operations: 1`, `availability: "unavailable"`, `exit_code: 0`)
  - `DISPLAY=:98 aidev smoke`: 19/19 PASS
- **進捗経路への影響**: 独立最終レビュー通過後に `T11.sql-workflow-live-linux`, `T11.sql-workflow-live-windows`, `T11.sql-plan-live-linux`, `T11.sql-plan-live-windows`（計 `4/40`）を `accepted` へ更新予定（`90.5% → 91.2%`）。
