# Review — `20261212-native-sql-workflow-plan-linux`

## タスク点検ログ
- T1 round 1 (4 findings, all resolved): `drop_monitor_table` で `start_execute` 失敗時も `close_statement` を必ず実行、`fetch_monitor_records` の有界ループを総取得行数 `fetched_rows < max_rows` と残件数上限 `batch_size` に修正、`parse_delimited_import` の 1 列末尾空クォート行の保持を `field_start` で修正、`ImportTable`/`MonitorRecord`/`PlanNode`/`PlanSummary`/`PlanDetail`/`PlanCacheOutcome`/`CapturedPlan` の `Debug` 実装を秘匿化。
- cross round 1 (4 findings, all resolved): `hostserver_database_probe.rs` 単体試験の期待シナリオ配列を 6 種へ更新、`workflow::Evidence::maximum()` の `uncertain_from`/`uncertain_to` を `null` にして最大レシート予約長を確保、`hostserver_database_contract.py` の `plan()` で `db.close()` 失敗時の `available`/`unavailable` レシートを受理可能にし、`PlanFailure::dump_completed` を追加して先頭 `CALL` 失敗時の `sql_operations=0` を正確に報告するよう修正。

## 独立最終レビュー
- round 1: CHANGES_REQUESTED（MUST 3 / SHOULD 3 / NIT 2）→ コミット `8337cf5` で全件修正（`execute_sql_batch`/`execute_batch_insert`/`capture_self_plan` 非同期単体試験と Future Drop 取消追加、`fetch_monitor_records` への `dump_completed` 伝播、`dump_stmt` の防御的 `close_result`、`parse_delimited_import` の閉じクォート直後余剰文字拒否、`plan_peer` `fetch_rejected` の 1 行取得後失敗 `record_count=1` 検証、`test_hostserver_database_live.py` 不正受領契約試験追加、`design.md` `SqlRejected` 仕様同期、`cargo test --all-targets` 全件実行）。
- round 2（修正再レビュー）: **APPROVED**（MUST: 0 / SHOULD: 0 / NIT: 0）
- 対象 HEAD: `8337cf5d064542e76df791a89fb54f9307b18a73`
