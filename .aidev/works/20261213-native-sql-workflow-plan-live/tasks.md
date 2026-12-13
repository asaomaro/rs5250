# Tasks: 実機 IBM i (PUB400) SQL ワークフロー・プランキャッシュ検証

- [x] T1: `crates/hostserver/src/client/database/execute.rs` の `error_class == 1` SQL 分類修正と単体テスト追加、および `crates/hostserver/examples/hostserver_database_probe/plan.rs` の `DUMP_PLAN_CACHE_TOPN` 引数順修正を行い、Linux/Windows 両 OS でビルド・契約試験・実機 PUB400 `workflow` / `plan` 各 2 ラウンド検証・`aidev smoke` を完了する
      対象: `crates/hostserver/src/client/database/execute.rs`, `crates/hostserver/examples/hostserver_database_probe/plan.rs`
      壊れ得る操作: `ts5250-hostserver` Database 実行時の SQL 警告・エラー分類、`hostserver_database_probe` の `plan` シナリオ
      確認: `cargo test -p ts5250-hostserver --features client --all-targets --offline --locked`、Linux/Windows `hostserver-database-live.py`（`workflow`/`plan` 各 2 ラウンド）、`DISPLAY=:98 aidev smoke`
      AC: AC1, AC2, AC3, AC4
