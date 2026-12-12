# Test Result — `20261212-native-mcp-stdio`

- **対象 HEAD**: `c61dc6c21575d21cda1deedba4e208214b004c35`
- **実行環境**: Linux x86_64、専用 Xvfb `:98`（`1280x800x24`）、Node なし `PATH=/no-node-runtime`（サブプロセス試験・smoke）
- **実行結果**:
  - `cargo fmt -p ts5250-server -- --check`: exit 0
  - `cargo test -j 2 -p ts5250-server --lib mcp_stdio --offline --locked`: 6 passed, 0 failed
  - `cargo test -j 2 -p ts5250-server --test mcp_stdio --offline --locked`: 5 passed, 0 failed
  - `cargo test -j 2 -p ts5250-server --offline --locked`: 127 passed, 0 failed（unit 58 + account_init 2 + host_api 5 + mcp_http 5 + mcp_stdio 5 + server 52）
  - `DISPLAY=:98 aidev smoke`: exit 0 (`smoke: pass (exit 0, 19 本)`)
- **未確認範囲**: 実 IBM i 実機接続および Windows x86_64 環境での `ts5250-server mcp-stdio` 実行は未確認。
- **移行進捗への影響**: `T13.mcp-stdio`（`weight: 1/14`）を受入済みへ更新（`72.5% → 73.0%`、独立最終レビュー完了後に `migration-progress.py --write` / `--check` 実行）。
