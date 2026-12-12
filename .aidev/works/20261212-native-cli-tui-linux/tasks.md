# Tasks: 20261212-native-cli-tui-linux

## 方針・順序
T1（`crates/server/src/tui.rs`・`application/{mod,terminals}.rs`・`lib.rs`・`main.rs` の実装 + ユニットテスト + T1 独立 `taskcheck`）、T2（Node なしサブプロセス／実 Linux PTY 結合試験 `crates/server/tests/tui.rs` + `cargo test -p ts5250-server --offline --locked` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検）、T3（独立最終 `review` 後に前回スナップショット保存と `T13.cli-tui-linux` 進捗台帳更新）の 3 タスクで直列に実装・検証・commit/push する。

## 実装タスク
- [x] T1: `crates/server/src/tui.rs` を新設し、`application/{mod,terminals}.rs`・`lib.rs`・`main.rs` を結線して `ts5250-server tui --state-dir <directory> --session <id> [--scope personal|shared] [--host-ca-der <file>]`（HTTP 非待受け・`RawTermGuard`・インクリメンタル `KeyParser`・TN5250/TN3270/VT プロトコル別入力変換・ANSI レンダラ・全終了経路での確実な後始末と `settings.lock` 解放）とユニットテストを実装し、T1 独立 `taskcheck` を完了する。
      対象: `crates/server/src/tui.rs`, `crates/server/src/application/mod.rs`, `crates/server/src/application/terminals.rs`, `crates/server/src/lib.rs`, `crates/server/src/main.rs`
      依存: なし
      AC: AC1, AC2, AC3, AC4
- [x] T2: Node なしサブプロセスおよび Linux 実 PTY 結合試験 `crates/server/tests/tui.rs` を追加し、CLI 異常・`WrongKind`・`--scope shared`・合成 TN5250 接続/画面描画/秘匿欄非露出/キー入力 (`Enter` `0xF1`)・TLS fail-closed・ホスト切断/到達不能・`Ctrl+Q`/`SIGTERM`/EOF/`BrokenPipe`/実 PTY raw モード復元と `settings.lock` 解放を検証し、`cargo test -p ts5250-server --offline --locked`・`DISPLAY=:98 aidev smoke`・独立 `cross` 点検を完了する。
      対象: `crates/server/tests/tui.rs`
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
- [ ] T3: T1〜T2 の実装・結合検証・独立点検および独立最終 `review` を完了したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T13.cli-tui-linux` のみを受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる。
      対象: `docs/migration/snapshots/before-20261212-cli-tui-linux.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T2
      AC: AC5

## 変更と検証の対応
- T1: `cargo test -j 2 -p ts5250-server --lib tui --offline --locked` + `cargo fmt -p ts5250-server -- --check` + T1 独立 `taskcheck`
- T2: `cargo test -j 2 -p ts5250-server --offline --locked` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
