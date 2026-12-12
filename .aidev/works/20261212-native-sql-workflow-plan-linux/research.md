# Research — `20261212-native-sql-workflow-plan-linux`

## 調査対象と事実確認

### 1. 現行 `ts5250-hostserver` Database クライアント構造 (`crates/hostserver/src/client/database/`)
- `Database` は認証済み `Connection` を 1 本消費して `open` され、以下の公開操作を提供する:
  - `prepare(&mut self, sql: &SqlText, kind: StatementKind, deadline: Deadline) -> Result<StatementToken, DatabaseFailure>`
  - `start_execute(&mut self, statement: &StatementToken, bindings: &[Binding<'_>]) -> Result<PendingOperation<'_>, DatabaseFailure>` → `.run(deadline).await -> Result<Execution, ExecutionFailure>`
  - `start_fetch(&mut self, result: ResultToken, count: NonZeroU32) -> Result<PendingFetch<'_>, DatabaseFailure>` → `.run(deadline).await -> Result<FetchBatch, FetchFailure>`
  - `close_result(&mut self, result: ResultToken, deadline: Deadline) -> Result<(), DatabaseFailure>`
  - `close_statement(&mut self, statement: StatementToken, deadline: Deadline) -> Result<(), DatabaseFailure>`
  - `close(self, deadline: Deadline) -> Result<LocalCloseOutcome, DatabaseFailure>`
- 取消制御: `Database::cancel_ticket()` と別認証 `Database` 接続による取消 API（`cancel.rs`）が既に存在し、`Deadline::after(duration)` による共有絶対期限と `DatabaseFailure`（`DatabaseFailureCause`, `DatabaseStage`, `Delivery`, `ConversationState`）が完備されている。
- 診断情報: `ExecutionFailure` / `DatabaseFailure` および `Execution::diagnostics()` / `SqlcaRef` から `sqlcode()` と `sqlstate()` を参照できる（`transaction.rs` で使用済み）。

### 2. 移行元 `../ts5250/packages/hostserver/src/db/` の原典確認
- **SQL 取込・INSERT・バッチ** (`insert.ts`, `upload-prepare.ts`):
  - コミットメント制御なしのバッチ INSERT で途中失敗した場合、直前までに成功した行を「確定した行数（`committedRows`）」、失敗したバッチ/行の範囲を「不確定範囲（`uncertainRange`）」として分けて返す。
  - パラメータマーカー付き INSERT は 1 つの準備済み文を再利用して行を実行し、終了・失敗後に文を解放する。
- **SQL プラン・キャッシュ・取得** (`plan-cache.ts`, `plan-capture.ts`, `plan-model.ts`):
  - プランキャッシュ一覧は `CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', '<TABLE>', 'RUNTIME', <N>)` を用い、返った `QTEMP.<TABLE>` からモニター記録（`QQRID`, `QQUCNT`, `QQ1000`, `QQTFN`, `QQTLN`, `QQTOTR` 等）を取得して文単位にグループ化する。
  - 権限不足は **`SQLCODE -443` かつ `SQLSTATE 38501`** の組み合わせのみを権限不足として分類する（他の SQLCODE を権限不足と誤判定しない）。
  - 自ジョブ採取は `QTEMP` モニター表から対象文のレコードを読み出し、構造化プラン（文・走査表一覧・演算子ノード一覧・記録件数）へ構築し、完了・失敗にかかわらず `DROP TABLE QTEMP.<TABLE>` で後片付けする。

### 3. 既存 compiled probe と検証ハーネス (`hostserver_database_probe.rs`, `hostserver_database_contract.py`, `test_hostserver_database_probe.py`)
- `hostserver_database_probe.rs` は `names!(Scenario { ReadOnly=>"read_only", Lob=>"lob", Transaction=>"transaction", Cancel=>"cancel" })` で閉じたシナリオ集合を定義し、`--self-check` で全シナリオの入力準備を Node なし PATH で検査する。
- `scripts/hostserver_database_contract.py` に `SCENARIOS`、`COUNTS`、およびシナリオごとの受領 JSON 検証器があり、`scripts/tests/test_hostserver_database_live.py:202` が `hostserver_database_probe.rs` の `Scenario::name` と `SCENARIOS` の完全一致を検証している。
- `scripts/tests/test_hostserver_database_probe.py` はコンパイル済み `hostserver_database_probe` を Node なし PATH で起動し、ローカル合成 TCP 対向（`frame`, `reply`, `request`, `parameters`, `sqlca` 応答等）で各シナリオの正常系・部分失敗・期限超過・取消・後片付けを検証しており、`aidev smoke` の 19 本に組み込まれている。
