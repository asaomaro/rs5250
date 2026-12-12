# Decisions — `20261212-native-sql-workflow-plan-linux`

- **D1: 既存 `Database` 所有者上へのレイヤー構築**
  - `workflow.rs` と `plan.rs` は `Database` の既存公開プリミティブ（`prepare`, `start_execute`, `start_fetch`, `close_result`, `close_statement`）の上位層として実装し、既存の wire/registry/cancel 不変条件をそのまま継承する。
- **D2: プランキャッシュ権限不足の厳格分類**
  - 移行元 `plan-cache.ts` と同じ実機根拠に基づき、`SQLCODE == -443 && SQLSTATE == "38501"` の組み合わせのみを `PlanUnavailableReason::InsufficientAuthority` へ分類し、他の SQL エラーは通常の `PlanFailure` として fail-closed に返す。
- **D3: プローブ受領契約の閉集合維持**
  - `hostserver_database_probe` の `workflow` / `plan` シナリオも既存 4 シナリオと同様、固定 SQL と閉じたカウント/分類 JSON のみを出力し、資格情報・SQL 本文・結果値・表名・診断本文は一切出力しない。
