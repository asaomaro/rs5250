# Tasks: 20261212-native-mcp-stdio

## 方針・順序
T1（`crates/server/src/mcp_stdio.rs`・`application/mod.rs`・`lib.rs`・`main.rs` の実装 + ユニットテスト + T1 独立 taskcheck）、T2（Node なしサブプロセス結合試験 `crates/server/tests/mcp_stdio.rs` + `cargo test -p ts5250-server --offline --locked` + `aidev smoke` + 独立 `cross` 点検）、T3（前回スナップショット保存と `T13.mcp-stdio` 進捗台帳更新）の 3 タスクで直列に実装・検証・commit/push する。

## 実装タスク
- [x] T1: `crates/server/src/mcp_stdio.rs` を新設し、`application/mod.rs`・`lib.rs`・`main.rs` を結線して `ts5250-server mcp-stdio [--state-dir <directory>] [--host-ca-der <file>]`（HTTP 非待受け・`stdout` プロトコル専用・有界バイト行読取・逐次 JSON-RPC ディスパッチ・EOF/シグナル/`BrokenPipe` 時の確実な後始末と `settings.lock` 解放）とユニットテストを実装し、T1 独立 `taskcheck` を完了する。
      対象: `crates/server/src/mcp_stdio.rs`, `crates/server/src/application/mod.rs`, `crates/server/src/lib.rs`, `crates/server/src/main.rs`
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T2: Node なしサブプロセス結合試験 `crates/server/tests/mcp_stdio.rs` を追加し、CLI 異常・`stdout` 純粋性・JSON-RPC 2.0 境界（パイプライン・改行なし EOF・不正 UTF-8・64 KiB 超過復帰・通知無出力）・MCP ライフサイクル・合成 TN5250 端末操作（秘匿欄マスク含む）・合成 Hostserver 操作（TLS fail-closed・機密非露出含む）・EOF/`SIGTERM`/`BrokenPipe` 終了と `settings.lock` 解放を検証し、`cargo test -p ts5250-server --offline --locked`・`aidev smoke`・独立 `cross` 点検を完了する。
      対象: `crates/server/tests/mcp_stdio.rs`
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [ ] T3: T1〜T2 の実装・結合検証・独立点検をコミット確定したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T13.mcp-stdio` のみを受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる（独立最終 `review` は `coding` 完了後に実施）。
      対象: `docs/migration/snapshots/before-20261212-mcp-stdio.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T2
      AC: AC6

## 変更と検証の対応
- T1: `cargo test -p ts5250-server --lib --offline --locked` + `cargo fmt -p ts5250-server -- --check` + T1 独立 `taskcheck`
- T2: `cargo test -p ts5250-server --offline --locked` + `cargo fmt -p ts5250-server -- --check` + `DISPLAY=:98 aidev smoke` + T1〜T2 横断 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
