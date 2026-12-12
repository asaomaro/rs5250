# Task Results: 20261212-native-save-dialog-windows

## T1: Windows 実 OS 保存ダイアログ実装＆ユニットテスト
- 変更ファイル:
  - `crates/desktop/src/save_dialog.rs`:
    - `dispatch_save_dialog_event` を Linux / Windows 共通化。
    - `#[cfg(target_os = "windows")]` に `comdlg32.dll` `GetSaveFileNameW`（`OPENFILENAMEW`, タイトル `"保存先を選択"`, `OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY`, `OFN_OVERWRITEPROMPT` 無効）と `user32.dll` `SetForegroundWindow` による `handle_download_event` / `notify_and_restore_focus` を実装。
    - `#[cfg(windows)]` ユニットテスト `check_destination_writable_preserves_readonly_files_and_rejects_dirs_on_windows` を追加。
  - `crates/desktop/src/main.rs`:
    - `#[cfg(target_os = "windows")]` の `on_download` で、`fixture_downloads` 指定時は既存固定保存（`terminal-webview-smoke.py` 用）を維持し、未指定時は `save_dialog::handle_download_event` を呼ぶよう結線。
- 検証:
  - Windows MSVC: `cargo.exe build -p ts5250-desktop --offline --locked`（警告 0）、`cargo.exe test -p ts5250-desktop --offline --locked`（4/4 passed）
  - Linux: `cargo test -p ts5250-desktop --offline --locked`（4/4 passed）

## T2: Windows 実 WebView2 ＋ 実 Win32 保存ダイアログ E2E smoke
- 追加ファイル:
  - `scripts/save-dialog-windows-smoke.py`（stdlib のみ、Node.js 非依存 PATH 事前検証、`--rounds 2` 既定）
- 検証:
  - Windows 11 native Python (`C:\Windows\py.exe -3 -I scripts\save-dialog-windows-smoke.py --rounds 2`): exit 0（2 ラウンド連続合格: 取消 `existing.txt` 保全＋`cancelled`、確定 `saved.txt` `"PAYLOAD:AB"`＋`saved`、書込不可 `readonly.txt` 保全＋`failed("保存先へ書き込めません")`＋パス/ユーザー名非漏洩、連続打鍵 `"ABCDEF"`・`activeId == "term-input"` フォーカス復帰、`CTRL_BREAK_EVENT` exit 0）
  - Linux 非退行: `DISPLAY=:98 python3 scripts/save-dialog-linux-smoke.py`（exit 0）
