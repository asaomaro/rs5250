# Task Results — `20261212-native-cli-tui-linux`

## T1: ネイティブ CLI/TUI サブコマンド (`ts5250-server tui`) と単体試験
- **変更ファイル**: `crates/server/src/tui.rs`, `crates/server/src/application/mod.rs`, `crates/server/src/application/terminals.rs`, `crates/server/src/lib.rs`, `crates/server/src/main.rs`
- **検証**:
  - `cargo fmt -p ts5250-server -- --check`: exit 0
  - `cargo test -j 2 -p ts5250-server --lib tui --offline --locked`: 4 passed, 0 failed（`parse_args`, `KeyParser` 読取境界・UTF-8・64 文字分割・ESC タイムアウト, `key_to_input_body` TN5250/TN3270/VT, `render_frame` `View`/`VersionedFrame`）
  - 独立 T1 `taskcheck`（`79b63991-9f34-4f2c-a5f3-1d4febca608b`）: 初回 `FAIL`（`call_input` の `Mutation.next` 取得・`push` 先頭での期限切れ ESC 破棄・`stopped` チェック追加）→ 修正再点検 `VERDICT: PASS` (`MUST: 0 / SHOULD: 0 / NIT: 0`)
- **進捗台帳への影響**: 結合試験・実 PTY 検証未完了のため `docs/migration/progress.json` 未変更。

## T2: Node なしサブプロセス・実 Linux PTY 結合試験と `cross` 点検
- **変更ファイル**: `crates/server/tests/tui.rs`, `crates/server/src/tui.rs`（`saturating_add`）
- **検証**:
  - `cargo fmt -p ts5250-server -- --check`: exit 0
  - `cargo test -j 2 -p ts5250-server --offline --locked`: 136 passed, 0 failed（`tests/tui.rs` 5 本含む: CLI 異常・`WrongKind`・`--scope shared`・`settings.lock` 競合、合成 TN5250 接続/描画/秘匿欄非露出/入力 `Enter` `0xF1`/`Ctrl+Q` 終了、TLS fail-closed・到達不能ホスト、`SIGTERM`/`stdin` EOF/実 `stdout` `BrokenPipe`/`HostClose` 終了と `settings.lock` 解放、実 Linux PTY での raw モード遷移・描画・決定論的 `XY\r` 往復・終了後 `termios` 復元）
  - `DISPLAY=:98 aidev smoke`: `smoke: pass (exit 0, 19 本)`
  - 独立 `cross` 点検（`531158c6-ea1e-4bf0-b4c9-e7bb018ae8df`）: 初回 `FAIL`（`Mode::BrokenPipe` の `stdin` 維持＋実書込み誘発、`Mode::HostClose` 追加、PTY テストの決定論的同期、`saturating_add`）→ 修正再点検 `VERDICT: PASS` (`MUST: 0 / SHOULD: 0 / NIT: 0`)
- **進捗台帳への影響**: 独立最終 `review` 未完了のため T3 で更新する。

## T3: 独立最終レビュー完了・移行進捗台帳の更新 (`T13.cli-tui-linux`)
- **変更ファイル**: `docs/migration/snapshots/before-20261212-cli-tui-linux.json`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261212-native-cli-tui-linux/{test-result.md,review.md,tasks.md,task-results.md}`
- **検証**:
  - 独立最終レビュー（`3317485f-3a6c-4d8d-81cf-f7874bf45218`）: `VERDICT: APPROVED` (`MUST: 0 / SHOULD: 0 / NIT: 0`)
  - `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`: pass (`T13.cli-tui-linux` 受入済みへ更新)
