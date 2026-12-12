# Task Results — `20261212-native-save-dialog-linux`

## T1: Linux GTK3 実保存ダイアログ・書込み可能性検査・フォーカス復帰実装
- **変更ファイル**: `crates/desktop/Cargo.toml`, `Cargo.lock`, `crates/desktop/src/policy.rs`, `crates/desktop/src/save_dialog.rs`, `crates/desktop/src/main.rs`
- **検証**:
  - `cargo fmt -p ts5250-desktop -- --check`: exit 0
  - `cargo test -j 2 -p ts5250-desktop --offline --locked`: 4 passed, 0 failed（`allowed_download`、`sanitize_filename`、`check_destination_writable` の読取専用ファイル保全・読取専用ディレクトリ拒否）
  - `cargo build -j 2 -p ts5250-desktop --offline --locked`: exit 0（警告ゼロ）
  - 独立 T1 `taskcheck`（`c151b396-0cab-4d78-995c-9690582213c2`）: `VERDICT: PASS` (`MUST: 0 / SHOULD: 1 / NIT: 1`)、SHOULD-1（`#[cfg(unix)]`）と NIT-1（非 Linux `allow(dead_code)`）を即時反映・再テスト済み
- **進捗台帳への影響**: 実 X11/GTK3 結合試験未完了のため `docs/migration/progress.json` 未変更。
