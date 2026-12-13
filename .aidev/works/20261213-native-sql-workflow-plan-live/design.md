# Design: 20261213-native-sql-workflow-plan-live

## 1. `crates/hostserver/src/client/database/execute.rs`
- `inspect_diagnostics` で SQL リターンコードクラスとして `matches!(diagnostics.error_class(), 1 | 7)` を受け入れる（AC1）。
  - `warnings && sql_class && diagnostics.return_code() > 0 && full && warning_state` → 正常警告として受理（`+7905 / 01567`）。
  - `sql_class && diagnostics.return_code() < 0` → `DatabaseFailureCause::SqlRejected` として分類（`-443 / 38501` 等が `plan.rs::is_auth_failure` へ到達）。
  - その他の未知クラス・負の SQLCA 単独は従来通り `UnclassifiedSql` を維持する。
- 単体テストを追加し、`error_class == 1` の警告（`+7905 / 01567`）と負エラー（`-443 / 38501`）を検証する。

## 2. `crates/hostserver/examples/hostserver_database_probe/plan.rs`
- `CALL QSYS2.DUMP_PLAN_CACHE_TOPN('QTEMP', 'TS5250PLN', 5, 'RUNTIME')` へ修正する（AC1）。

## 3. 両 OS ビルド・実機 PUB400 検証・回帰確認
- Linux (`cargo build/test -p ts5250-hostserver --features client ...`) と Windows MSVC (`%TEMP%\rs5250-win-target`) で `hostserver_database_probe` を再ビルドし、`scripts/hostserver-database-live.py` で `workflow`・`plan` を各 2 ラウンド実行する（AC2, AC3）。
- `DISPLAY=:98 aidev smoke`（19 本）および `migration-progress.py` で回帰なしを確認する（AC4）。
