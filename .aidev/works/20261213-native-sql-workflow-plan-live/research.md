# Research: 20261213-native-sql-workflow-plan-live

## 実機 PUB400 一次観測（数値診断のみ、本文・識別子なし）
1. `workflow`（`DECLARE GLOBAL TEMPORARY TABLE TS5250WF ...`）:
   - `stage=Execute class=1 rc=7905 recs=1`, `SQLCA[0] shape=Full code=Some(7905) state=Some("01567")`。
   - IBM i の `QTEMP` 非ジャーナル一時表作成に対する正常警告（SQLCODE `+7905`, SQLSTATE `01567`）だが、`execute.rs:1148` が `error_class() == 7` のみを許容していたため `UnclassifiedSql` で失敗していた。
2. `plan`（旧 `CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', 'TS5250PLN', 'RUNTIME', 5)`）:
   - `stage=Execute class=1 rc=-420 recs=1`, `SQLCA[0] shape=Full code=Some(-420) state=Some("22018")`。
   - 移行元原典 `../ts5250/packages/hostserver/src/db/plan-cache.ts:93`（実機確認済み）の引数順は `('QTEMP', table, topN, 'RUNTIME')` であり、第 3 引数が整数 `5`、第 4 引数が `'RUNTIME'`。さらに IBM i `QZDASOINIT` は実行時 SQL エラーを `error_class == 1` で返すため、`execute.rs:1154` が `error_class == 7` のみに限定していると `-443 / 38501` が `SqlRejected` にならず `is_auth_failure` で分類できなかった。
