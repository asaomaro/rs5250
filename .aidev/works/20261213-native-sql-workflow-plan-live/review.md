# Review: 20261213-native-sql-workflow-plan-live (`T11.sql-workflow-live-*`, `T11.sql-plan-live-*`)

- **独立最終レビュアー**: Independent Final SQL Workflow/Plan Live Reviewer (`b79c1fb6-ada6-4a84-8897-09701eecd48e`)
- **判定**: `APPROVED`（MUST 0 / SHOULD 0 / NIT 2）
- **点検要点**:
  - `crates/hostserver/src/client/database/execute.rs` (`validate_semantics`): `matches!(diagnostics.error_class(), 1 | 7)` により IBM i `QZDASOINIT` の SQL リターンコードクラス `1` を `7` と同等に分類しつつ、非 SQL クラス・`warnings = false`・負の SQLCA 単独の unknown-outcome 安全性を維持。
  - `crates/hostserver/examples/hostserver_database_probe/plan.rs` および `scripts/tests/test_hostserver_database_probe.py`: `CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', 'TS5250PLN', 5, 'RUNTIME')` へ統一（移行元原典と一致）。
  - 新設 2 単体テスト、19/19 `aidev smoke`、Linux x86_64・Windows 11 x86_64 実機 PUB400 各 2/2 ラウンド（`workflow`・`plan`）の全証跡を確認、秘密・識別子漏洩なし。
