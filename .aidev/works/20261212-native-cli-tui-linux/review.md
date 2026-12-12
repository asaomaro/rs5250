# Review — `20261212-native-cli-tui-linux`

- **独立最終レビュアー**: `3317485f-3a6c-4d8d-81cf-f7874bf45218`（Independent Final CLI/TUI Reviewer, `research`）
- **対象 HEAD**: `b8d6070b775ae0ce0465598baefe023b22888e22` (`feature/native-cli-tui-linux`)
- **判定**: `VERDICT: APPROVED` (`MUST: 0 / SHOULD: 0 / NIT: 0`)

## 確認結果
- **AC1**: `ts5250-server tui --state-dir <dir> --session <id> [--scope personal|shared] [--host-ca-der <file>]` が HTTP を待受けずにインプロセス `Api` + `application::terminals` へ直接接続し、`--help`・引数異常・`WrongKind`・`settings.lock` 排他競合を固定エラーで拒否することを確認。
- **AC2**: `render_frame`（`View` / `VersionedFrame`、`\r\n`、`saturating_mul`/`saturating_add`）、`KeyParser`（UTF-8/CSI/SS3 分割再構成・64 文字分割・50ms ESC タイムアウト・64 バイト上限）、`key_to_input_body`（TN5250/TN3270/VT 契約）、秘匿欄 (`0x27` `"SECRET"`) 非露出と `XY\r` → `Enter` (`0xF1`) 往復を確認。
- **AC3**: TLS fail-closed（CA 不在／不一致、平文フォールバックなし）、到達不能・接続タイムアウト・`state == "failed"` の非ゼロ終了、`state == "closed"` (`HostClose`) の正常終了、`RawTermGuard` の `stty` fail-closed 復元を確認。
- **AC4**: `Ctrl+Q` / `Ctrl+C` / `stdin` EOF / `SIGINT`・`SIGTERM` / `stdout` `BrokenPipe` 全経路で単一終了シーケンス（`call_disconnect` → `writes.close()` → `api.shutdown()` → `runtime.shutdown_timeout()` → `writes.wait()` → `drop(settings)` → `drop(raw_guard)`）が実行され `settings.lock` と `termios` が復元されることを確認。
- **AC5**: Node 非依存サブプロセス試験・実 Linux PTY 結合試験（`tests/tui.rs` 5 本）・`cargo test -p ts5250-server --offline --locked` (136 passed)・`DISPLAY=:98 aidev smoke` (19 本) を確認し、未検証範囲（TN3270/VT 実ソケット、Windows、実 IBM i / OS IME）を区別して記録していることを確認。
- **規約**: 新規 crate ゼロ、Node.js 実行依存ゼロ、旧互換・移行層ゼロ、`AGENTS.md` 遵守。
