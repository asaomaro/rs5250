# Design — `20261212-native-sql-workflow-plan-linux`

## 1. SQL 取込・INSERT・バッチ公開 API (`crates/hostserver/src/client/database/workflow.rs`)
`ts5250_hostserver::client::database` から以下を公開（`pub use workflow::{...}`）する。

### 1.1 有界 CSV/TSV 取込パーサー
- `pub struct ImportLimits { pub max_rows: usize, pub max_columns: usize, pub max_cell_bytes: usize }`（`Default`: 10,000 行 / 128 列 / 4,096 バイト）
- `pub struct ImportTable { pub headers: Vec<String>, pub rows: Vec<Vec<String>> }`
- `pub enum ImportError { EmptyInput, UnterminatedQuote, RaggedRow { row: usize, expected: usize, actual: usize }, LimitExceeded }`
- `pub fn parse_delimited_import(input: &str, delimiter: char, limits: ImportLimits) -> Result<ImportTable, ImportError>`:
  - RFC 4180 準拠のダブルクォート・`""` エスケープ・CRLF/LF 改行・末尾空行の無視を処理し、ヘッダー列数と一致しない行（`RaggedRow`）・閉じないクォート・上限超過を fail-closed で拒否する。

### 1.2 パラメータ付きバッチ INSERT (`execute_batch_insert`)
- `pub struct BatchInsertReport`:
  - `pub committed_rows: usize`（直前までに確実に完了した行数）
  - `pub uncertain_range: Option<RangeInclusive<usize>>`（失敗した 1 始まり行番号範囲。成功時は `None`）
  - `pub statement_closed: bool`（準備済み文の明示的後片付け成否）
- `pub struct BatchInsertFailure`:
  - `pub report: BatchInsertReport`
  - `pub failure: DatabaseFailure`
- `pub async fn execute_batch_insert(db: &mut Database, insert_sql: &SqlText, rows: &[Vec<SqlValue>], deadline: Deadline, cleanup_deadline: Deadline) -> Result<BatchInsertReport, BatchInsertFailure>`:
  1. 空 `rows` の場合はホストへ送らず `committed_rows: 0, uncertain_range: None, statement_closed: true` を返す。
  2. `db.prepare(insert_sql, StatementKind::Command, deadline).await` で INSERT 文を 1 回準備する（失敗時は `committed_rows: 0, uncertain_range: None, statement_closed: true`）。
  3. 各行（1 始まり index `i`）を `Binding::input(val)` 配列へ組み立て、`db.start_execute(&stmt, &bindings)` → `.run(deadline).await` で実行する。
     - 実行が `Ok(exec)` で結果セットが返っていれば `db.close_result(res, cleanup_deadline).await` で解放しつつ `committed_rows += 1` とする。
     - 実行が `Err(err)` の場合は `uncertain_range = Some(i..=i)` を記録し、ループを打ち切って Step 4 の後片付けへ進む。
  4. 正常・失敗・期限超過・取消にかかわらず `db.close_statement(stmt, cleanup_deadline).await` を必ず呼び、`statement_closed` を記録する（対向が応答停止している場合は `cleanup_deadline` で有界終了し `statement_closed = false` を返す。本体成功時に `close_statement` のみ失敗した場合は `Err(BatchInsertFailure)` を返す）。

### 1.3 SQL バッチ順序実行 (`execute_sql_batch`)
- `pub struct SqlBatchReport`:
  - `pub completed_statements: usize`
  - `pub uncertain_range: Option<RangeInclusive<usize>>`（失敗した 1 始まり文番号範囲。成功時は `None`）
  - `pub statement_closed: bool`
- `pub struct SqlBatchFailure`:
  - `pub report: SqlBatchReport`
  - `pub failure: DatabaseFailure`
- `pub async fn execute_sql_batch(db: &mut Database, statements: &[SqlText], deadline: Deadline, cleanup_deadline: Deadline) -> Result<SqlBatchReport, SqlBatchFailure>`:
  - 各文（1 始まり index `i`）を `prepare` → `start_execute` → 結果があれば `close_result` → `close_statement` の順で実行する。途中失敗・期限超過・取消時は直ちに停止して当該文の `close_statement(..., cleanup_deadline)` を試みたうえで `completed_statements`・`uncertain_range: Some(i..=i)`・`statement_closed` を返す。

## 2. SQL プラン・キャッシュ・取得公開 API (`crates/hostserver/src/client/database/plan.rs`)
`ts5250_hostserver::client::database` から以下を公開（`pub use plan::{...}`）する。

### 2.1 モニター記録モデルと権限不足分類
- `pub const PLAN_CACHE_AUTH_SQLCODE: i32 = -443;`
- `pub const PLAN_CACHE_AUTH_SQLSTATE: &str = "38501";`
- `pub fn is_plan_cache_auth_failure(sqlcode: i32, sqlstate: &str) -> bool`
- `pub struct MonitorRecord { pub record_id: i32, pub statement_id: String, pub sql_text: String, pub table_name: String, pub table_library: String, pub estimated_rows: Option<i64> }`
- `pub struct PlanNode { pub record_id: i32, pub label: &'static str, pub table: Option<String>, pub estimated_rows: Option<i64> }`
- `pub struct PlanSummary { pub statement_id: String, pub statement: String, pub tables: Vec<String>, pub record_count: usize }`
- `pub struct PlanDetail { pub statement_id: String, pub statement: String, pub tables: Vec<String>, pub nodes: Vec<PlanNode>, pub record_count: usize }`
- `decode_monitor_row`（内部共通ヘルパー、`list_plan_cache` と `capture_self_plan` の双方で使用）: 5 列（`QQRID` 整数, `QQUCNT` 文字列, `QQ1000` 文字列, `QQTFN` 文字列, `QQTLN` 文字列）または 6 列（任意 6 列目 `QQTOTR` 整数、`None` 許容）を `MonitorRecord` へ変換する。
- `pub fn summarize_monitor_records(records: &[MonitorRecord]) -> Vec<PlanSummary>`
- `pub fn build_plan_detail(statement_id: &str, records: &[MonitorRecord]) -> Option<PlanDetail>`

### 2.2 プランキャッシュ一覧取得 (`list_plan_cache`) と自ジョブ計画取得 (`capture_self_plan`)
- `pub enum PlanUnavailableReason { InsufficientAuthority }`
- `pub struct PlanCleanup { pub result_closed: bool, pub statement_closed: bool, pub table_dropped: bool }`
- `pub enum PlanCacheOutcome`:
  - `Available { items: Vec<PlanSummary>, details: Vec<PlanDetail>, record_count: usize, cleanup: PlanCleanup }`
  - `Unavailable { reason: PlanUnavailableReason, cleanup: PlanCleanup }`
- `pub struct PlanFailure { pub partial_records: usize, pub cleanup: PlanCleanup, pub failure: DatabaseFailure }`
- `pub async fn list_plan_cache(db: &mut Database, dump_call_sql: &SqlText, select_sql: &SqlText, drop_sql: &SqlText, max_rows: usize, deadline: Deadline, cleanup_deadline: Deadline) -> Result<PlanCacheOutcome, PlanFailure>`:
  1. `dump_call_sql`（例: `CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP','TS5250PLN','RUNTIME',5)`）を `prepare` → `start_execute` → `close_statement(..., cleanup_deadline)` で実行する。
     - 実行応答の SQLCA 診断が `is_plan_cache_auth_failure(sqlcode, sqlstate)`（`-443 / 38501`）であれば `close_statement` を試行する。`Database` は `SqlRejected` 時にローカル接続を fail-closed で閉じるため、`failure.cleanup().local_closed()` が `true` の場合は `statement_closed: false` のまま `Ok(PlanCacheOutcome::Unavailable { reason: InsufficientAuthority, cleanup: PlanCleanup { result_closed: true, statement_closed, table_dropped: false } })` を返す（`QTEMP` 表は未作成のため `DROP` しない）。
     - その他のエラー・期限超過・取消は `close_statement` を試みて `Err(PlanFailure)` を返す。
  2. `select_sql` を `prepare` → `start_execute` → `start_fetch` ループ（最大 `max_rows` 行まで有界取得）で読み出し、共通 `decode_monitor_row` で `Vec<MonitorRecord>` へ格納する。
  3. 取得完了・途中失敗・期限超過・取消のいずれでも、`close_result(..., cleanup_deadline)` → `close_statement(..., cleanup_deadline)` → `drop_sql`（`DROP TABLE QTEMP.TS5250PLN` を `cleanup_deadline` で実行）を必ず試みて `PlanCleanup` を記録する。
  4. 取得および必須後片付け（`result_closed && statement_closed && table_dropped`）がすべて成功したときのみ `Ok(PlanCacheOutcome::Available { items, details, record_count: records.len(), cleanup })` を返す。途中失敗または後片付け失敗時は `Err(PlanFailure { partial_records, cleanup, failure })` を返す（1.2 節と統一の fail-closed 契約）。
- `pub struct CapturedPlan { pub detail: Option<PlanDetail>, pub record_count: usize, pub cleanup: PlanCleanup }`
- `pub async fn capture_self_plan(db: &mut Database, select_sql: &SqlText, drop_sql: &SqlText, statement_id: &str, max_rows: usize, deadline: Deadline, cleanup_deadline: Deadline) -> Result<CapturedPlan, PlanFailure>`:
  - `select_sql` から共通 `decode_monitor_row` で有界取得し、`build_plan_detail(statement_id, &records)` を構築、正常・失敗にかかわらず `close_result` → `close_statement` → `drop_sql` で後片付けを行う。本体成功時でも後片付け失敗時は `Err(PlanFailure)` を返す。

## 3. compiled probe と受領契約の拡張
- **`crates/hostserver/examples/hostserver_database_probe.rs`**:
  - `Scenario` へ `Workflow => "workflow"`、`Plan => "plan"` を追加（`Scenario::ALL` は 6 種）。
  - `hostserver_database_probe/workflow.rs`:
    - 固定 CSV 入力（`id,val\n1,10\n2,20\n`）を `parse_delimited_import` で検証し、固定 `QTEMP.TS5250WF` に対して `execute_sql_batch`（DECLARE: 1 操作）→ `execute_batch_insert`（2 行 INSERT: 2 操作）→ `execute_sql_batch`（DROP: 1 操作、DECLARE 成功後は INSERT 失敗時も必ず試行）を実行する（`sql_operations` は完了した SQL 操作数 `0..=4`）。
    - 受領 JSON の `workflow` オブジェクトは `{ "parsed_rows": 0..=2, "committed_rows": 0..=2, "uncertain_from": null|1..=2, "uncertain_to": null|1..=2, "batch_completed": 0..=2, "statement_closed": bool, "table_dropped": bool }` のみとし、SQL 本文・値・資格情報は一切出力しない。
  - `hostserver_database_probe/plan.rs`:
    - 固定 `QTEMP.TS5250PLN` に対して `list_plan_cache` を実行する（`sql_operations` は DUMP=1, SELECT=1, DROP=1 の完了数 `0..=3`）。
    - 受領 JSON の `plan` オブジェクトは `{ "availability": "available"|"unavailable"|"failed", "summary_count": 0..=64, "detail_node_count": 0..=256, "record_count": 0..=256, "statement_closed": bool, "table_dropped": bool }` のみとし、SQL 本文・表名・資格情報は一切出力しない。
- **`scripts/hostserver_database_contract.py`**:
  - `SCENARIOS = ("read_only", "lob", "transaction", "cancel", "workflow", "plan")`
  - `COUNTS = {"read_only": 3, "lob": 3, "transaction": 14, "cancel": 2, "workflow": 4, "plan": 3}`（`COUNTS[scenario]` は当該シナリオの `sql_operations` 上限）
  - `workflow(value, count, ok)`: `ok == True` のときは `count == 4`, `committed_rows == 2`, `uncertain_from is None`, `uncertain_to is None`, `statement_closed is True`, `table_dropped is True` を必須とし、`ok == False` のときは部分完了整合（`0 <= count <= 4`）を検証する。
  - `plan(value, count, ok)`:
    - `availability == "available"`: `ok == True` かつ `count == 3`, `table_dropped is True`, `statement_closed is True`
    - `availability == "unavailable"`: `count == 1`, `summary_count == 0`, `detail_node_count == 0`, `record_count == 0`, `table_dropped is False`（`SqlRejected` で `Database` がローカル切断した場合は `statement_closed is False`）
    - `availability == "failed"`: `ok == False` かつ `0 <= count <= 3`
- **`scripts/hostserver-database-live.py` / `scripts/tests/test_hostserver_database_live.py` / `docs/reference/native-hostserver-database.md`**:
  - 新シナリオ 2 種を同期し、シナリオ表と手順を追記する。

## 4. 固定対向ループバック結合試験 (`scripts/tests/test_hostserver_database_probe.py`)
コンパイル済み `hostserver_database_probe` を Node なし PATH で起動し、ローカル合成 TCP 対向で以下を検証する。
- **`workflow` ケース**:
  1. 正常完了（CSV 2 行取込 → DECLARE → 2 行パラメータ INSERT → DROP、`ok=true`, `sql_operations=4`, `committed_rows=2`, `statement_closed=true`, `table_dropped=true`, 秘密非出力）
  2. 部分完了（1 行目 INSERT 成功・2 行目 SQL 拒否 → `ok=false`, `committed_rows=1`, `uncertain_from=2`, `uncertain_to=2`, `Database` の `SqlRejected` fail-closed 切断を確認）
  3. 期限超過（対向応答遅延による deadline 超過 → `ok=false`, `failure.error == "timeout"`, 秘密非出力）
- **`plan` ケース**:
  1. 正常取得（`DUMP_PLAN_CACHE_TOPN` 成功 → モニター 2 行返却 → `DROP TABLE` 後片付け、`ok=true`, `sql_operations=3`, `availability="available"`, `summary_count=1`, `detail_node_count=2`, `record_count=2`, `table_dropped=true`, 秘密非出力）
  2. 権限不足（`DUMP_PLAN_CACHE_TOPN` が `SQLCODE -443 / SQLSTATE 38501` 返却 → `ok=true`, `sql_operations=1`, `availability="unavailable"`, `summary_count=0`, `statement_closed=true`, `table_dropped=false`）
  3. 部分完了・期限超過（fetch 途中で SQL エラーまたは deadline 超過 → `ok=false`, `availability="failed"`, 後片付け `close_result`/`close_statement`/`DROP TABLE` 試行確認、秘密非出力）
- **全体回帰検証と台帳更新**:
  - `cargo build -p ts5250-hostserver --features client --examples --offline --locked` および `cargo test -j 2 -p ts5250-hostserver --features client --all-targets --offline --locked` を通過し、既存の `DISPLAY=:98 aidev smoke`（`--self-check`・`test_hostserver_database_live.py`・`test_hostserver_database_probe.py` を包含）を通過する。
  - 独立最終レビュー承認後に前回スナップショットを保存し、`docs/migration/progress.json` の `T11.sql-workflow-api-linux` と `T11.sql-plan-api-linux` を受入済みへ更新する。

## 5. 要件（AC）との対応
- AC1 → 1 節（`workflow.rs` + 単体試験）
- AC2 → 2 節（`plan.rs` + 単体試験）
- AC3 → 3 節・4 節（`hostserver_database_probe/{workflow,plan}.rs`, `test_hostserver_database_probe.py`）
- AC4 → 3 節・4 節（`hostserver_database_contract.py`, `hostserver-database-live.py`, `test_hostserver_database_live.py`, `native-hostserver-database.md`, `aidev smoke`, `progress.json`）
