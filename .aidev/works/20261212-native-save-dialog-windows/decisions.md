# Decisions: 20261212-native-save-dialog-windows

## D1: Windows 保存ダイアログ API に `comdlg32.dll` `GetSaveFileNameW` を直接 FFI で使う
- **判断**: 新規クレート（`windows` / `rfd` 等）を追加せず、`crates/desktop/src/save_dialog.rs` 内の `#[cfg(target_os = "windows")]` ブロックで `comdlg32.dll` の `GetSaveFileNameW` と `user32.dll` の `SetForegroundWindow` を直接リンクする。
- **理由**: `crates/desktop/Cargo.toml` の依存と `Cargo.lock` を増やさずオフラインビルド（`--offline --locked`）をそのまま維持でき、ダイアログタイトル（`"保存先を選択"`）・`OFN_OVERWRITEPROMPT` 無効化・`OFN_NOCHANGEDIR`・親 `HWND` モーダル所有を正確に制御できるため。

## D2: `--fixture-downloads` 経路は Windows でも既存動作を維持する
- **判断**: `crates/desktop/src/main.rs` の Windows `on_download` は `fixture_downloads.is_some()` なら既存の固定保存（`terminal-webview-smoke.py` 用）を実行し、`None` の通常製品起動時のみ `save_dialog::handle_download_event` を実行する。
- **理由**: 既に受入済みの Windows 印刷出力ダウンロード検証（`terminal-webview-smoke.py --printer-hpt` 等）を退行させずに、通常利用時の実 OS 保存ダイアログを有効化できるため。

## D3: E2E smoke のテスト用保存先は Win32 保存ダイアログのファイル名欄へ直接入力する
- **判断**: `scripts/save-dialog-windows-smoke.py` は製品バイナリへテスト専用フラグや保存先上書きフックを追加せず、実 Win32 保存ダイアログのファイル名欄へ一時ディレクトリ配下の完全パスを入力して `IDCANCEL` / `IDOK` を実行する。
- **理由**: ユーザーの `%USERPROFILE%\Downloads` を一切汚さずに、未改造の製品バイナリで実 OS 保存ダイアログのパス選択・取消・確定・読取専用失敗・フォーカス復帰を検証できるため。

## D4: Windows E2E の書込不可失敗検証は NTFS ACL 書込拒否 `(WD,AD)` を使い、`FILE_ATTRIBUTE_READONLY` はユニットテストで直接検証する
- **判断**: `scripts/save-dialog-windows-smoke.py` では `readonly.txt` に対して `icacls <file> /deny *S-1-1-0:(WD,AD)`（データ書込・追記拒否）を設定して `GetSaveFileNameW` → `check_destination_writable` の失敗経路を検証し、`FILE_ATTRIBUTE_READONLY` 自体の非破壊拒否は `crates/desktop/src/save_dialog.rs` の Windows ユニットテスト `check_destination_writable_preserves_readonly_files_and_rejects_dirs_on_windows` で直接検証する。
- **理由**: Windows 11 の Explorer スタイル `GetSaveFileNameW` は `FILE_ATTRIBUTE_READONLY` 属性付きファイルに対してダイアログ内部で独自の警告モーダルを出して返却しないため。NTFS `(WD,AD)` 拒否を使うことで `GetSaveFileNameW` がパスを返し、`ts5250-desktop.exe` 本体の `check_destination_writable` 非破壊拒否・固定日本語通知・フォーカス復帰・既存バイト保全を E2E で確実に通過できる。
