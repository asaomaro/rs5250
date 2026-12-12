# Task Results — `20261212-native-mcp-stdio`

## T1: MCP stdio トランスポートと `ts5250-server mcp-stdio` サブコマンド実装
- **変更ファイル**: `crates/server/src/mcp_stdio.rs`, `crates/server/src/application/mod.rs`, `crates/server/src/lib.rs`, `crates/server/src/main.rs`
- **検証**:
  - `cargo fmt -p ts5250-server` + `cargo test -j 2 -p ts5250-server --lib mcp_stdio --offline --locked`: 6 passed, 0 failed (`parse_args`, `read_bounded_line` 境界, `Interrupted` 再試行, `write_reply` `BrokenPipe` 分類)
  - `cargo build -j 2 -p ts5250-server --bin ts5250-server --offline --locked`: exit 0
- **独立 `taskcheck`**: `VERDICT: PASS` (`MUST: 0 / SHOULD: 0 / NIT: 1`; `bf0c724d-fea4-476f-b922-64cb011fa7ae`)
- **進捗台帳への影響**: 結合試験・smoke 未完了のため `docs/migration/progress.json` 未変更。
