# Research: Windows実OS保存ダイアログ（T5.save-dialog-windows）

## 既存実装の確認

1. `crates/desktop/src/save_dialog.rs`:
   - `sanitize_filename(path: &Path) -> String` と `check_destination_writable(path: &Path) -> Result<(), &'static str>` は既にクロスプラットフォーム実装済み（現在は `#[cfg_attr(not(target_os = "linux"), allow(dead_code))]`）。
   - `handle_download_event` と `notify_and_restore_focus` は現在 `#[cfg(target_os = "linux")]` のみ実装されている。
   - Linux 実装は `DownloadEvent::Requested` で `policy::allowed_download` を検証 → GTK3 `FileChooserDialog` を表示（`set_do_overwrite_confirmation(false)`）→ 取消時は `"cancelled"` / `"保存をキャンセルしました"`、確定時は `check_destination_writable` で非破壊検査し失敗なら `"failed"` / `"保存先へ書き込めません"`、成功なら `*destination = path` かつ `pending_downloads.fetch_add(1, Ordering::SeqCst)` して `true` を返す。
   - `DownloadEvent::Finished` は `pending_downloads` のデクリメントに成功した場合のみ `"saved"` / `"保存しました"` または `"failed"` / `"保存に失敗しました"` を通知し、取消・拒否由来の cancel 完了イベントを無視する。
2. `crates/desktop/src/main.rs`（L401–L434）:
   - `#[cfg(not(target_os = "linux"))]` の `on_download` は現在 `fixture_downloads` が `Some` の場合のみ固定保存（`terminal-webview-smoke.py` の印刷出力ダウンロード検証用）を行い、`None` の場合は単純に `return true;` している。
   - したがって Windows では `fixture_downloads.is_some()` の既存経路をそのまま残し、`fixture_downloads.is_none()` の通常経路で `save_dialog::handle_download_event` を呼ぶことで、既存 `terminal-webview-smoke.py` を壊さずに実 OS 保存ダイアログを統合できる。
3. `crates/desktop/Cargo.toml`:
   - 外部クレートを追加せず、Windows 標準システム DLL（`comdlg32.dll` の `GetSaveFileNameW`、`user32.dll` の `SetForegroundWindow`）を直接 FFI 宣言することで依存増・ビルド時間増を避けられる。
   - Tauri 2.12.5 の `webview.window().hwnd()` は Windows で `tauri::Result<HWND>`（`hwnd.0: *mut c_void`）を返す。
4. Windows における `check_destination_writable` と読取専用ファイル:
   - Windows で `FILE_ATTRIBUTE_READONLY` が設定された既存ファイルに対し `OpenOptions::new().write(true).open(path)` は `ErrorKind::PermissionDenied` を返し、ファイル内容を 1 バイトも変更・切り詰めない。
   - 既存ディレクトリに対する `symlink_metadata(path).is_dir()` 拒否、未存在ファイルに対する親ディレクトリの一時プローブ作成・削除も Windows NTFS 上でそのまま動作する。
5. Windows 実 OS 保存ダイアログの自動検証方法:
   - `OPENFILENAMEW` に `OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY` を指定し `OFN_OVERWRITEPROMPT` を付けずに `GetSaveFileNameW` を呼ぶと、Windows 11 ではクラス名 `#32770`・タイトル `"保存先を選択"` のモーダルダイアログが開く。
   - `scripts/save-dialog-windows-smoke.py` は Node.js 非依存 PATH で未改造の `ts5250-desktop.exe` を起動し、Win32 `EnumWindows` / `GetWindowTextW` で `"保存先を選択"` ダイアログを検出、ダイアログ内のファイル名入力欄へテスト用一時ディレクトリ配下のパスを入力して `IDCANCEL`（取消）または `IDOK`（確定）を実行し、既存ファイル保全・新規書込・読取専用失敗・`ts5250:save-dialog` 通知・主ウィンドウ／入力欄へのフォーカス復帰を検証できる。
