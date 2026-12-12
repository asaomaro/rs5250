# Tasks: 20261212-native-auto-print-linux

## 方針・順序
T1（`settings/shared.rs` の `auto_print_printer` 追加・`validate_printer_name` 単一真実源、`printer/os_print.rs` の Linux `lp` 自動出力・`0600` 一時ファイル RAII・タイムアウト/取消 `kill+wait` 回収、`application/settings.rs` と `printer/{mod,report,association}.rs` への結線・単体試験 + T1 独立 `taskcheck`）、T2（合成 TN5250 プリンター対向結合試験 `crates/server/tests/auto_print.rs` + `cargo test -j 2 -p ts5250-server --offline --locked` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検）、T3（独立最終 `review` 後に前回スナップショット保存と `T13.auto-print-linux` 進捗台帳更新）の 3 タスクで直列に実装・検証・commit/push する。

## 実装タスク
- [x] T1: `crates/server/src/settings/shared.rs` に `auto_print_printer: Option<String>` と `validate_printer_name` を追加し、`crates/server/src/printer/os_print.rs`（Linux `lp` 自動出力・`0600` 一時ファイル RAII・タイムアウト/取消 `kill+wait`・単体試験）を新設、`crates/server/src/application/settings.rs`・`crates/server/src/application/access.rs`・`crates/server/src/settings/store.rs`・`crates/server/src/printer/{mod,report,association}.rs` へ結線し、`cargo fmt -p ts5250-server -- --check`・`cargo test -j 2 -p ts5250-server --lib printer --offline --locked`・T1 独立 `taskcheck` を完了する。
      対象: `crates/server/src/settings/shared.rs`, `crates/server/src/settings/store.rs`, `crates/server/src/application/settings.rs`, `crates/server/src/application/access.rs`, `crates/server/src/printer/os_print.rs`, `crates/server/src/printer/report.rs`, `crates/server/src/printer/mod.rs`, `crates/server/src/printer/association.rs`
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2: 合成 TN5250 プリンター対向結合試験 `crates/server/tests/auto_print.rs`（権限境界 403/200・不正プリンター名 400・個人スコープ非継承・SCS PDF 自動印刷・HPT raw 自動印刷・`Cleared` 非適用・非ゼロ終了/タイムアウト/取消/`lp`不在/`auto_pdf`併用片側失敗の fail-closed と子プロセス回収と一時ファイルゼロ残留と実パス非露出）を追加し、`cargo test -j 2 -p ts5250-server --offline --locked`・`DISPLAY=:98 aidev smoke`・独立 `cross` 点検を完了する。
      対象: `crates/server/tests/auto_print.rs`
      依存: T1
      AC: AC1, AC2, AC3, AC4
- [ ] T3: 独立最終 `review` を完了したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T13.auto-print-linux` を受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる。
      対象: `docs/migration/snapshots/before-20261212-auto-print-linux.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T2
      AC: AC4

## 変更と検証の対応
- T1: `cargo fmt -p ts5250-server -- --check` + `cargo test -j 2 -p ts5250-server --lib printer --offline --locked` + T1 独立 `taskcheck`
- T2: `cargo test -j 2 -p ts5250-server --offline --locked` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
