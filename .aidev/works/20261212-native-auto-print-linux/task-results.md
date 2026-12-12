# Task Results — `20261212-native-auto-print-linux`

## T1 (`settings/shared.rs`, `printer/os_print.rs`, `printer/{mod,report,association}.rs`, `application/settings.rs`)
- 対象: 共有スコープ `PrinterPolicy` への `auto_print_printer` 追加と単一真実源 `validate_printer_name`、Linux `lp` 自動出力モジュール `os_print.rs`（`0600` 一時ファイル RAII・`Stdio::null()`・タイムアウト/取消 `kill+wait`）、および `Report::prepare` / `Entry::auto_decide` 結線。
- 検証:
  - `cargo fmt -p ts5250-server -- --check` → exit 0
  - `cargo test -j 2 -p ts5250-server --lib printer --offline --locked` → 9 passed, 0 failed
  - 独立 `taskcheck` round 1 (`CHECK: ok`, nit 2 件修正・再検証済み)
