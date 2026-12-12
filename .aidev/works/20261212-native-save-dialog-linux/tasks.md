# Tasks: 20261212-native-save-dialog-linux

## 方針・順序
T1（`crates/desktop` の `policy::allowed_download`・`save_dialog.rs`・`main.rs` Linux GTK3 `FileChooserDialog` 保存ダイアログ＋`pending_downloads`＋フォーカス復帰実装・単体試験・ビルド・T1 独立 `taskcheck`）、T2（Linux 実 X11/GTK3 結合試験 `scripts/save-dialog-linux-smoke.py` で取消/確定/書込み失敗と既存ファイル保全・実打鍵フォーカス復帰を検証・`DISPLAY=:98 aidev smoke`・独立 `cross` 点検）、T3（独立最終 `review` 後に前回スナップショット保存と `T5.save-dialog-linux` 進捗台帳更新）の 3 タスクで直列に実装・検証・commit/push する。

## 実装タスク
- [x] T1: `crates/desktop/Cargo.toml`（Linux 向け既存 `gtk = "0.18"`）・`crates/desktop/src/policy.rs`（`allowed_download`）・`crates/desktop/src/save_dialog.rs`（`sanitize_filename`・`check_destination_writable`・GTK3 保存ダイアログ＋同期破棄＋フォーカス復帰）・`crates/desktop/src/main.rs`（`on_download` + `pending_downloads`）を実装し、`cargo test -j 2 -p ts5250-desktop --offline --locked`・`cargo build -j 2 -p ts5250-desktop --offline --locked`・T1 独立 `taskcheck` を完了する。
      対象: `crates/desktop/Cargo.toml`, `Cargo.lock`, `crates/desktop/src/policy.rs`, `crates/desktop/src/save_dialog.rs`, `crates/desktop/src/main.rs`
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2: Linux Xvfb (`DISPLAY=:98`) 上で Node なし PATH にて実 `ts5250-desktop` と実 OS GTK3 保存ダイアログを X11/Xtst で駆動する結合試験 `scripts/save-dialog-linux-smoke.py`（取消＋既存ファイル保全＋実打鍵復帰、確定保存＋内容一致＋実打鍵復帰、`readonly.txt` 指定による書込み失敗通知＋既存ファイル保全＋実打鍵復帰）を追加・実行し、`DISPLAY=:98 aidev smoke` と独立 `cross` 点検を完了する。
      対象: `scripts/save-dialog-linux-smoke.py`
      依存: T1
      AC: AC1, AC2, AC3, AC4
- [ ] T3: T1〜T2 の実装・結合検証・独立点検および独立最終 `review` を完了したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T5.save-dialog-linux` のみを受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる。
      対象: `docs/migration/snapshots/before-20261212-save-dialog-linux.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T2
      AC: AC4

## 変更と検証の対応
- T1: `cargo fmt -p ts5250-desktop -- --check` + `cargo test -j 2 -p ts5250-desktop --offline --locked` + `cargo build -j 2 -p ts5250-desktop --offline --locked` + T1 独立 `taskcheck`
- T2: `DISPLAY=:98 /usr/bin/python3 scripts/save-dialog-linux-smoke.py` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
