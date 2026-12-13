# Requirements: 実機 IBM i (PUB400) SQL ワークフロー・プランキャッシュ検証（T11.sql-workflow-live-* / T11.sql-plan-live-*）

## 目的
移行進捗の以下 4 経路を、実機 IBM i（PUB400・許可済み平文条件）で検証し受け入れる:
- `T11.sql-workflow-live-linux` / `T11.sql-workflow-live-windows`: SQL 取込・INSERT・バッチ（QTEMP 一時表）を実機で完了する。
- `T11.sql-plan-live-linux` / `T11.sql-plan-live-windows`: SQL プラン・キャッシュ・取得（PUB400 での権限不足 `-443/38501` 分類と閉鎖）を実機で完了する。

## スコープ
- 実機 PUB400 観測で露呈した 2 件の欠陥修正:
  1. `crates/hostserver/src/client/database/execute.rs`: IBM i Database Host Server（QZDASOINIT）が SQL 警告／エラーで返す `error_class == 1`（`+7905 / 01567`, `-443 / 38501` 等）を `error_class == 7` と同様に SQL 警告・`SqlRejected` として分類する。
  2. `crates/hostserver/examples/hostserver_database_probe/plan.rs`: `CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', 'TS5250PLN', 5, 'RUNTIME')` の第 3・第 4 引数順を IBM i 原典（移行元 `packages/hostserver/src/db/plan-cache.ts:93` と同一）へ是正する。
- Linux x86_64・Windows 11 x86_64 双方での再ビルド・契約試験・PUB400 実機 2 ラウンド検証。

## 受け入れ基準（AC）
- [ ] AC1: `execute.rs` の `error_class == 1` SQL 警告（`+7905 / 01567`）および SQL 拒否（`-443 / 38501`）分類と `plan.rs` 引数順修正が、`cargo test -p ts5250-hostserver --features client --all-targets --offline --locked` および合成 probe 試験（`test_hostserver_database_probe.py`）を通ること。
- [ ] AC2: Linux x86_64 で `scripts/hostserver-database-live.py` により `workflow`・`plan` が実機 PUB400 で各 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`）すること（`workflow`: `parsed_rows: 2, committed_rows: 2, batch_completed: 2, table_dropped: true`, `plan`: `availability: "unavailable"` または `"available"`、閉鎖確認）。
- [ ] AC3: Windows 11 x86_64 で `C:\Windows\py.exe -3 -I scripts\hostserver-database-live.py` により `workflow`・`plan` が実機 PUB400 で各 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`）すること。
- [ ] AC4: 証跡に秘密・実ホスト識別子・SQL 本文・結果値を含めず、`DISPLAY=:98 aidev smoke`（19 本）および `migration-progress.py --check` / `test_migration_progress.py` が通ること。
