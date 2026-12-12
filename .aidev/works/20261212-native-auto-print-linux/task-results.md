# Task Results — `20261212-native-auto-print-linux`

## T1 (`settings/shared.rs`, `printer/os_print.rs`, `printer/{mod,report,association}.rs`, `application/settings.rs`)
- 対象: 共有スコープ `PrinterPolicy` への `auto_print_printer` 追加と単一真実源 `validate_printer_name`、Linux `lp` 自動出力モジュール `os_print.rs`（`0600` 一時ファイル RAII・`Stdio::null()`・タイムアウト/取消 `kill+wait`）、および `Report::prepare` / `Entry::auto_decide` 結線。
- 検証:
  - `cargo fmt -p ts5250-server -- --check` → exit 0
  - `cargo test -j 2 -p ts5250-server --lib printer --offline --locked` → 9 passed, 0 failed
  - 独立 `taskcheck` round 1 (`CHECK: ok`, nit 2 件修正・再検証済み)

## T2 (`crates/server/tests/auto_print.rs`)
- 対象: 合成 TN5250 プリンター対向 + 合成 `lp` 実行ファイルによる権限境界・入力検証・個人スコープ非継承・SCS PDF / HPT raw / Cleared・失敗/タイムアウト/切断取消/`lp`不在/`auto_pdf`併用片側失敗の結合検証。
- 検証:
  - `cargo test -j 2 -p ts5250-server --test auto_print --offline --locked` → 3 passed, 0 failed
  - `cargo test -j 2 -p ts5250-server --offline --locked` → 全テスト pass
  - `DISPLAY=:98 aidev smoke` → exit 0 (19/19 pass)
  - 独立 `cross` taskcheck (`CHECK: ok`, 0 findings)
- 未検証範囲: Windows OS プリンター自動印刷 (`T13.auto-print-windows`)、実 CUPS サーバー・物理プリンター、実 IBM i ホスト。

## T3 (独立最終レビュー・進捗台帳更新)
- 独立最終レビュー: APPROVED (`MUST 0 / SHOULD 0 / NIT 2`)
- スナップショット保存: `docs/migration/snapshots/before-20261212-auto-print-linux.json`
- 受入追加経路: `T13.auto-print-linux` (`1/28`)
- 台帳検証: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
