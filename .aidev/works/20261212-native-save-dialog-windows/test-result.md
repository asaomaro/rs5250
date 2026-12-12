# Test Result: 20261212-native-save-dialog-windows

- 対象 HEAD: `b5d1531` + 本 work 差分（`crates/desktop/src/save_dialog.rs`, `crates/desktop/src/main.rs`, `scripts/save-dialog-windows-smoke.py`）
- 受入経路への影響: `T5.save-dialog-windows`（`1/15`）を受入可能にする

## 実行結果

1. **Windows MSVC ビルド＆ユニットテスト**
   - コマンド: `cargo.exe build -p ts5250-desktop --offline --locked && cargo.exe test -p ts5250-desktop --offline --locked`（`$env:CARGO_TARGET_DIR = "$env:TEMP\rs5250-win-target"`）
   - 結果: **PASS**（exit 0、警告 0、`4 passed; 0 failed` — `check_destination_writable_preserves_readonly_files_and_rejects_dirs_on_windows` を含む）
2. **Windows 11 実 OS 保存ダイアログ E2E smoke（Node 非依存 PATH・2 ラウンド連続）**
   - コマンド: `C:\Windows\py.exe -3 -I scripts\save-dialog-windows-smoke.py --rounds 2`
   - 結果: **PASS**（exit 0、`rounds: 2`, `node_free_path: true`, 両ラウンドとも `cancel_preserved: true`, `saved_payload: "PAYLOAD:AB"`, `readonly_preserved: true`, `input_value: "ABCDEF"`, `active_id: "term-input"`, `events: [cancelled("保存をキャンセルしました"), saved("保存しました"), failed("保存先へ書き込めません")]`, パス／ユーザー名非漏洩, `exit_code: 0`）
3. **Linux 非退行（ユニットテスト＋GTK3 保存ダイアログ E2E smoke）**
   - コマンド: `cargo test -p ts5250-desktop --offline --locked && cargo build -p ts5250-desktop --offline --locked && DISPLAY=:98 python3 scripts/save-dialog-linux-smoke.py`
   - 結果: **PASS**（exit 0、`4 passed; 0 failed`、`{"ok": true, "cancel_preserved_existing_and_focused": true, "confirm_saved_and_focused": true, "readonly_failed_preserved_and_focused": true, "no_path_leak": true, "nodefree_desktop": true}`）
4. **全体 smoke**
   - コマンド: `DISPLAY=:98 $AIDEV smoke`
   - 結果: **PASS**（exit 0、19/19 本すべて通過）

## 未検証・対象外

- macOS 保存ダイアログ（`T5.macos-scope`）、Windows 印刷ダイアログ（`T5.print-windows`）、OS IME（`T5.ime-windows`）、実 IBM i ホスト接続は本 work の対象外。
