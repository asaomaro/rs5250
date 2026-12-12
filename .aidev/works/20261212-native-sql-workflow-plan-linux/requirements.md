# Requirements — `20261212-native-sql-workflow-plan-linux`

## 目的
移行進捗台帳（`docs/migration/progress.json`）の `T11.sql-workflow-api-linux`（`linux x86_64`, 重み `1/40`: 「SQL取込・INSERT・バッチをnative API/probeで完了する」）および `T11.sql-plan-api-linux`（`linux x86_64`, 重み `1/40`: 「SQLプラン・キャッシュ・取得をnative API/probeで完了する」）が受入済みの状態になること。
具体的には、`ts5250-hostserver` の公開ライブラリ（`client::database`）とコンパイル済みプローブ（`hostserver_database_probe`）で SQL 取込・INSERT・バッチおよび SQL プラン・キャッシュ・取得を提供し、ローカル固定対向（合成 TCP ループバック）に対して対象操作、部分完了、期限・取消、後片付け、秘密非出力がすべて確認できている状態を達成する。

## 対象範囲
1. **SQL 取込・INSERT・バッチ公開 API (`crates/hostserver/src/client/database/workflow.rs`)**:
   - 有界 CSV/TSV 取込パーサー（クォート・エスケープ・CRLF/LF・列数不整合拒否・最大行数/列数上限）を提供する。
   - 既存の `Database` 所有者上でパラメータ付き INSERT を有界バッチ実行する `execute_batch_insert`、および複数 SQL 文を順序実行する `execute_sql_batch` を提供する。
   - 途中失敗・期限超過・取消時に「確定済み件数（`committed_rows` / `completed_statements`）」「不確定範囲（`uncertain_range`）」「失敗分類」を分けて返し、statement / result の明示的解放（後片付け）を必ず実行する。
2. **SQL プラン・キャッシュ・取得公開 API (`crates/hostserver/src/client/database/plan.rs`)**:
   - プランキャッシュ一覧取得（`list_plan_cache`：`QSYS2.DUMP_PLAN_CACHE_TOPN` により `QTEMP` 一時表へ採取・取得・分類）および自ジョブ計画取得（`capture_self_plan`）を提供する。
   - プランキャッシュ権限不足（`SQLCODE -443` かつ `SQLSTATE 38501`）を通常の SQL/通信エラーと明確に区別し、`PlanCacheOutcome::Unavailable` として返す。
   - 採取したモニター記録から構造化プラン要約・詳細（`PlanSummary`, `PlanDetail`, `PlanNode`）を構築し、正常・部分完了・期限超過・取消のいずれでも result / statement 解放と `QTEMP` 一時表の後片付けを実行する。
3. **compiled probe 拡張 (`crates/hostserver/examples/hostserver_database_probe.rs`, `hostserver_database_probe/{workflow,plan}.rs`, `scripts/hostserver_database_contract.py`, `scripts/hostserver-database-live.py`, `scripts/tests/test_hostserver_database_live.py`)**:
   - `hostserver_database_probe` の閉じたシナリオへ `workflow` と `plan` を追加する（`--self-check` で入力準備のみを Node なし PATH で検査し、資格情報・SQL 本文・結果値・診断本文を出力しない）。
   - `scripts/hostserver_database_contract.py`、`scripts/hostserver-database-live.py`、および `scripts/tests/test_hostserver_database_live.py` の許可シナリオ集合と受領契約を同期する。
4. **固定対向ループバック結合検証・文書同期・台帳反映 (`scripts/tests/test_hostserver_database_probe.py`, `docs/reference/native-hostserver-database.md`, `aidev smoke`, `docs/migration/progress.json`)**:
   - `scripts/tests/test_hostserver_database_probe.py` へコンパイル済み `hostserver_database_probe` とローカル合成 TCP 対向を結ぶ `workflow`（正常・部分完了・期限超過/取消・後片付け・秘密非出力）および `plan`（正常取得・`-443/38501` 権限不足・部分完了・期限超過/取消・後片付け・秘密非出力）の結合試験を追加する。
   - `docs/reference/native-hostserver-database.md` へ `workflow` / `plan` の公開手順とシナリオ表を追記する。
   - `cargo build -p ts5250-hostserver --features client --examples --offline --locked`、`cargo test -j 2 -p ts5250-hostserver --features client --all-targets --offline --locked`、および既存の `DISPLAY=:98 aidev smoke` を通過し、独立最終レビュー承認後に `docs/migration/progress.json` の `T11.sql-workflow-api-linux` と `T11.sql-plan-api-linux` を受入済みへ更新する。

## 対象外（未検証として明記）
- 実 IBM i ホストでの検証（`T11.sql-workflow-live-linux`, `T11.sql-plan-live-linux`）
- Windows 向け検証（`T11.sql-workflow-api-windows`, `T11.sql-plan-api-windows` 等）
- HTTP / MCP / Web UI への SQL ワークフロー・プラン画面結線

## 受け入れ基準（AC）
- [ ] AC1: （SQL 取込・INSERT・バッチ公開 API）`ts5250_hostserver::client::database` が有界 CSV/TSV 取込パーサー、`execute_batch_insert`、および `execute_sql_batch` を公開し、正常完了、途中失敗時の確定件数・不確定範囲の分離、期限超過・取消、および statement / result の明示的後片付けを単体試験で確認できる。
- [ ] AC2: （SQL プラン・キャッシュ・取得公開 API）`ts5250_hostserver::client::database` が `list_plan_cache` と `capture_self_plan` を公開し、モニター記録からのプラン要約・詳細構築、`SQLCODE -443 / SQLSTATE 38501` の権限不足分類、部分完了・期限超過・取消、および result / statement / `QTEMP` 一時表の後片付けを単体試験で確認できる。
- [ ] AC3: （compiled probe の固定対向結合検証）`hostserver_database_probe` が `workflow` と `plan` の閉じたシナリオを備え、`--self-check`（Node なし PATH）および `scripts/tests/test_hostserver_database_probe.py` の合成 TCP ループバック対向で対象操作・部分完了・期限/取消・後片付け・秘密非出力を検証できる。
- [ ] AC4: （全体試験・smoke・文書・台帳更新）`docs/reference/native-hostserver-database.md`、`scripts/hostserver_database_contract.py`、`scripts/hostserver-database-live.py`、`scripts/tests/test_hostserver_database_live.py` が同期され、`cargo test -j 2 -p ts5250-hostserver --features client --all-targets --offline --locked` および `DISPLAY=:98 aidev smoke` を通過し、独立最終レビュー承認後に `docs/migration/progress.json` の `T11.sql-workflow-api-linux` と `T11.sql-plan-api-linux` を受入済みへ更新できる。
