# Review — `20261212-native-sql-workflow-plan-linux`

## タスク点検ログ
- T1 round 1 (4 findings, all resolved): `drop_monitor_table` で `start_execute` 失敗時も `close_statement` を必ず実行、`fetch_monitor_records` の有界ループを総取得行数 `fetched_rows < max_rows` と残件数上限 `batch_size` に修正、`parse_delimited_import` の 1 列末尾空クォート行の保持を `field_start` で修正、`ImportTable`/`MonitorRecord`/`PlanNode`/`PlanSummary`/`PlanDetail`/`PlanCacheOutcome`/`CapturedPlan` の `Debug` 実装を秘匿化。
