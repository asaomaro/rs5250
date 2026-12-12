# Task Results — `20261212-native-mcp-stdio`

## T1: MCP stdio トランスポートと `ts5250-server mcp-stdio` サブコマンド実装
- **変更ファイル**: `crates/server/src/mcp_stdio.rs`, `crates/server/src/application/mod.rs`, `crates/server/src/lib.rs`, `crates/server/src/main.rs`
- **検証**:
  - `cargo fmt -p ts5250-server` + `cargo test -j 2 -p ts5250-server --lib mcp_stdio --offline --locked`: 6 passed, 0 failed (`parse_args`, `read_bounded_line` 境界, `Interrupted` 再試行, `write_reply` `BrokenPipe` 分類)
  - `cargo build -j 2 -p ts5250-server --bin ts5250-server --offline --locked`: exit 0
- **独立 `taskcheck`**: `VERDICT: PASS` (`MUST: 0 / SHOULD: 0 / NIT: 1`; `bf0c724d-fea4-476f-b922-64cb011fa7ae`)
- **進捗台帳への影響**: 結合試験・smoke 未完了のため `docs/migration/progress.json` 未変更。

## T2: Node なしサブプロセス結合試験と回帰確認
- **変更ファイル**: `crates/server/src/mcp_stdio.rs`（`tokio::time::timeout` を `runtime.block_on(async { ... })` 内へ修正）, `crates/server/tests/mcp_stdio.rs`
- **検証**:
  - `cargo fmt -p ts5250-server -- --check`: exit 0
  - `cargo test -j 2 -p ts5250-server --test mcp_stdio --offline --locked`: 5 passed, 0 failed（Node なし `PATH=/no-node-runtime` で実バイナリ起動、CLI/stdout 純粋性、JSON-RPC 2.0 境界・64 KiB 超過復帰・通知無出力・改行なし EOF、5250 端末 E2E + 秘匿欄マスク、全 7 ホストサービスツール + TLS 未設定/未信頼 CA fail-closed + 機密非露出、EOF/`SIGTERM`/`BrokenPipe` 終了とソケット切断・`settings.lock` 解放・空 `stderr`）
  - `cargo test -j 2 -p ts5250-server --offline --locked`: 127 passed, 0 failed（unit 58 + account_init 2 + host_api 5 + mcp_http 5 + mcp_stdio 5 + server 52）
  - `DISPLAY=:98 aidev smoke`（専用 Xvfb `:98` `1280x800x24`）: `smoke: pass (exit 0, 19 本)`
  - 独立 `cross` taskcheck（`9cacbbcb-05ab-4b42-ae70-ed4a75c9bfd1`）: 初回 `FAIL`（`--host-ca-der` 未信頼 CA 検証追加・残り 3 ホストツール追加・Test 5 空 `stderr` 検証追加）→ 修正再点検 `VERDICT: PASS` (`MUST: 0 / SHOULD: 0 / NIT: 0`)
- **未確認範囲**: 実 IBM i 実機および Windows 環境での `ts5250-server mcp-stdio` 実行は未確認（本試験は Linux x86_64 上の固定対向合成 TN5250 / Hostserver）。
- **進捗台帳への影響**: T3 にて `T13.mcp-stdio` を更新予定。
