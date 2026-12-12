# Task Results — `20261212-native-cli-tui-linux`

## T1: ネイティブ CLI/TUI サブコマンド (`ts5250-server tui`) と単体試験
- **変更ファイル**: `crates/server/src/tui.rs`, `crates/server/src/application/mod.rs`, `crates/server/src/application/terminals.rs`, `crates/server/src/lib.rs`, `crates/server/src/main.rs`
- **検証**:
  - `cargo fmt -p ts5250-server -- --check`: exit 0
  - `cargo test -j 2 -p ts5250-server --lib tui --offline --locked`: 4 passed, 0 failed（`parse_args`, `KeyParser` 読取境界・UTF-8・64 文字分割・ESC タイムアウト, `key_to_input_body` TN5250/TN3270/VT, `render_frame` `View`/`VersionedFrame`）
  - 独立 T1 `taskcheck`（`79b63991-9f34-4f2c-a5f3-1d4febca608b`）: 初回 `FAIL`（`call_input` の `Mutation.next` 取得・`push` 先頭での期限切れ ESC 破棄・`stopped` チェック追加）→ 修正再点検 `VERDICT: PASS` (`MUST: 0 / SHOULD: 0 / NIT: 0`)
- **進捗台帳への影響**: 結合試験・実 PTY 検証未完了のため `docs/migration/progress.json` 未変更。
