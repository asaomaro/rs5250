# Review — `20261212-native-sql-workflow-plan-linux`

## タスク点検ログ
- T1 round 1 (4 findings, all resolved): `drop_monitor_table` で `start_execute` 失敗時も `close_statement` を必ず実行、`fetch_monitor_records` の有界ループを総取得行数 `fetched_rows < max_rows` と残件数上限 `batch_size` に修正、`parse_delimited_import` の 1 列末尾空クォート行の保持を `field_start` で修正、`ImportTable`/`MonitorRecord`/`PlanNode`/`PlanSummary`/`PlanDetail`/`PlanCacheOutcome`/`CapturedPlan` の `Debug` 実装を秘匿化。
- cross round 1 (4 findings, all resolved): `hostserver_database_probe.rs` 単体試験の期待シナリオ配列を 6 種へ更新、`workflow::Evidence::maximum()` の `uncertain_from`/`uncertain_to` を `null` にして最大レシート予約長を確保、`hostserver_database_contract.py` の `plan()` で `db.close()` 失敗時の `available`/`unavailable` レシートを受理可能にし、`PlanFailure::dump_completed` を追加して先頭 `CALL` 失敗時の `sql_operations=0` を正確に報告するよう修正。
