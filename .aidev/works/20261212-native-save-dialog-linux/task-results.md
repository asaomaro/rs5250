# Task Results — `20261212-native-save-dialog-linux`

## T1: Linux GTK3 実保存ダイアログ・書込み可能性検査・フォーカス復帰実装
- **変更ファイル**: `crates/desktop/Cargo.toml`, `Cargo.lock`, `crates/desktop/src/policy.rs`, `crates/desktop/src/save_dialog.rs`, `crates/desktop/src/main.rs`
- **検証**:
  - `cargo fmt -p ts5250-desktop -- --check`: exit 0
  - `cargo test -j 2 -p ts5250-desktop --offline --locked`: 4 passed, 0 failed（`allowed_download`、`sanitize_filename`、`check_destination_writable` の読取専用ファイル保全・読取専用ディレクトリ拒否）
  - `cargo build -j 2 -p ts5250-desktop --offline --locked`: exit 0（警告ゼロ）
  - 独立 T1 `taskcheck`（`c151b396-0cab-4d78-995c-9690582213c2`）: `VERDICT: PASS` (`MUST: 0 / SHOULD: 1 / NIT: 1`)、SHOULD-1（`#[cfg(unix)]`）と NIT-1（非 Linux `allow(dead_code)`）を即時反映・再テスト済み
- **進捗台帳への影響**: 実 X11/GTK3 結合試験未完了のため `docs/migration/progress.json` 未変更。

## T2: Linux 実 OS X11/GTK3 保存ダイアログ結合試験と `cross` 点検
- **変更ファイル**: `scripts/save-dialog-linux-smoke.py`
- **検証**:
  - `DISPLAY=:98 /usr/bin/python3 scripts/save-dialog-linux-smoke.py`: `{"ok": true, "cancel_preserved_existing_and_focused": true, "confirm_saved_and_focused": true, "readonly_failed_preserved_and_focused": true, "no_path_leak": true, "nodefree_desktop": true}`（無改造 `ts5250-desktop`, Node 非依存 PATH, 非 root UID での `0444` 強制、実 X11/Xtst 打鍵による取消・確定・読取専用失敗・既存ファイル完全保全・固定日本語メッセージ厳密一致・全 3 経路フォーカス復帰を確認）
  - `DISPLAY=:98 aidev smoke`: `smoke: pass (exit 0, 19 本)`
  - 独立 `cross` 点検（`e7b7cddd-7305-400a-bda0-1f806e94d653`）: `VERDICT: PASS` (`MUST: 0 / SHOULD: 1 / NIT: 1`)、SHOULD（`X11Driver()` の `Popen` 前初期化）と NIT（固定日本語メッセージ厳密一致検査）を即時反映・再実行通過済み
- **進捗台帳への影響**: 独立最終 `review` 後に T3 で更新する。
