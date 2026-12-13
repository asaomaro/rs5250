# Decisions: 20261213-native-sql-workflow-plan-live

## D1: IBM i `QZDASOINIT` の SQL リターンコードクラス `1` を `execute.rs` で `7` と同等に分類する
- **判断**: `crates/hostserver/src/client/database/execute.rs` の `inspect_diagnostics` で `matches!(diagnostics.error_class(), 1 | 7)` を SQL クラスとして扱う。
- **理由**: 実機 PUB400（IBM i）の一次観測で、`DECLARE GLOBAL TEMPORARY TABLE` の正常警告（`+7905 / 01567`）も `CALL` 拒否エラー（`-420 / 22018`, `-443 / 38501`）も `error_class == 1` で返ることが確認されたため。

## D2: `DUMP_PLAN_CACHE_TOPN` の第 3・第 4 引数順を IBM i 原典へ合わせる
- **判断**: `crates/hostserver/examples/hostserver_database_probe/plan.rs` の SQL を `CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', 'TS5250PLN', 5, 'RUNTIME')` へ修正する。
- **理由**: 移行元 `../ts5250/packages/hostserver/src/db/plan-cache.ts:93` および実機 PUB400 の `-420/22018` 観測により、第 3 引数が整数（上位件数）、第 4 引数がカテゴリ文字列であるため。
