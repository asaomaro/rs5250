# Test Result — `20261212-native-sql-workflow-plan-linux`

- 結果: **PASS**
- 実行コマンド:
  1. `cargo fmt -p ts5250-hostserver -- --check` → exit 0
  2. `cargo test -j 2 -p ts5250-hostserver --features client --all-targets --offline --locked` → exit 0（398 lib tests + 全 integration tests + `hostserver_database_probe` 9 tests pass）
  3. `cargo build -j 2 -p ts5250-hostserver --features client --examples --offline --locked` → exit 0
  4. `DISPLAY=:98 aidev smoke` → exit 0（19/19 pass；`hostserver_database_probe --self-check` 6 scenarios、`test_hostserver_database_live.py` 12 tests OK、`test_hostserver_database_probe.py` 22 cases passed）
- 未検証範囲: 実 IBM i ホスト (`T11.sql-workflow-live-linux`, `T11.sql-plan-live-linux`)、別接続 `Database::cancel` 経由の `workflow`/`plan` 取消（`Future` drop による取消と `Deadline` 期限超過は検証済み）、Windows 環境、HTTP/MCP/Web UI 結線。
