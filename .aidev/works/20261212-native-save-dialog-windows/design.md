# Design: Windows実OS保存ダイアログ（T5.save-dialog-windows）

## 0. 依拠する既存の事実と対象 AC

- 既存の `crates/desktop/src/save_dialog.rs`（`sanitize_filename`, `check_destination_writable`）はクロスプラットフォーム実装済みであり、`check_destination_writable(path)` は既存ディレクトリや空パスを拒否し、既存ファイルは `truncate(false)` のまま `OpenOptions::new().write(true).open(path)` で非破壊検査し、未存在パスは親ディレクトリに一時プローブファイルを作成・即削除して書込可否を確認し、失敗時は固定エラー文言 `"保存先へ書き込めません"` を返す。
- 既存の `crates/desktop/src/main.rs`（`setup` クロージャ内）は `download_session`（所有サーバーの `origin` を保持）、`pending_downloads: Arc<AtomicUsize>`、`smoke: bool`、`fixture_downloads: Option<PathBuf>` を既に所有して `on_download` へ渡している。
- 対象要件（`requirements.md`）:
  - AC1: 通常実行時の同一オリジン／同一オリジン `blob:` 検証＋実 Win32 保存ダイアログ表示、`--fixture-downloads` 既存動作維持
  - AC2: 取消時の既存ファイル完全保全・`cancelled` / `"保存をキャンセルしました"` 通知（パス非漏洩）・主ウィンドウ／入力欄フォーカス復帰
  - AC3: 確定時の期待内容書込・`saved` / `"保存しました"` 通知（パス非漏洩）・主ウィンドウ／入力欄フォーカス復帰
  - AC4: 読取専用ファイル（`FILE_ATTRIBUTE_READONLY`）選択時の非破壊拒否・`failed` / `"保存先へ書き込めません"` 通知（パス非漏洩）・主ウィンドウ／入力欄フォーカス復帰
  - AC5: Windows MSVC ビルド／ユニットテスト警告ゼロ合格、Node.js 非依存 PATH 上の実 Windows 11 E2E smoke 2 ラウンド連続合格、Linux 非退行、`DISPLAY=:98 aidev smoke` 通過

## 1. アーキテクチャと責務分離

- `crates/desktop/src/save_dialog.rs`
  - 共通部: `sanitize_filename`, `check_destination_writable`, `dispatch_save_dialog_event`（`serde_json` で `status` / `message` をエスケープし `window.dispatchEvent(new CustomEvent('ts5250:save-dialog', { detail }))` と入力要素への `.focus()` を `webview.eval` で実行、および `smoke` 時の `{"event":"save-dialog","status":...}` 出力）。
  - Linux 固有部（`#[cfg(target_os = "linux")]`）: 既存 GTK3 `FileChooserDialog` 実装を維持。
  - Windows 固有部（`#[cfg(target_os = "windows")]`）:
    - `comdlg32.dll` `GetSaveFileNameW` 向けの `#[repr(C)] struct OpenFileNameW`（Win32 `OPENFILENAMEW` に対応、ポインタ／整数幅は `usize`・`*mut c_void` により 32/64-bit 両対応で `l_struct_size = size_of::<OpenFileNameW>() as u32`）を同期モーダル呼び出しする `pick_save_path_windows(hwnd_owner: *mut c_void, initial_dir: Option<&Path>, default_name: &str) -> Option<PathBuf>` を実装。
    - `pick_save_path_windows` は `lpstr_title` に UTF-16 NUL 終端の `"保存先を選択"`、`lpstr_file` に 32,768 UTF-16 コード単位バッファ（先頭に `default_name` を設定）、`lpstr_initial_dir` に `initial_dir`（存在する場合）、`flags` に `OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY`（`OFN_OVERWRITEPROMPT` は設定しない）を渡す。
    - `handle_download_event`:
      - `DownloadEvent::Requested { url, destination }`:
        1. `policy::allowed_download(&url, expected_origin)` が `false` なら `notify_and_restore_focus(..., "failed", "この保存要求は許可されていません", smoke)` して `false` を返す。
        2. 親 `HWND` を `webview.window().hwnd().map(|h| h.0).unwrap_or(std::ptr::null_mut())` で取得し、`initial_dir` を `destination.parent().filter(|p| p.is_dir()).map(Path::to_path_buf).or_else(|| std::env::current_dir().ok())`、`default_name` を `sanitize_filename(destination)` として `pick_save_path_windows(hwnd_owner, initial_dir.as_deref(), &default_name)` を呼ぶ。
        3. `None`（取消）なら `notify_and_restore_focus(..., "cancelled", "保存をキャンセルしました", smoke)` して `false` を返す。
        4. `Some(path)` に対し `check_destination_writable(&path)` を呼び、失敗なら `notify_and_restore_focus(..., "failed", message, smoke)` して `false` を返す。
        5. 成功なら `*destination = path`、`pending_downloads.fetch_add(1, Ordering::SeqCst)` して `true` を返す。
      - `DownloadEvent::Finished { success, .. }`:
        - `pending_downloads.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok()` が成立したときだけ、`success == true` なら `"saved"` / `"保存しました"`、`false` なら `"failed"` / `"保存に失敗しました"` を `notify_and_restore_focus` で通知する。
    - `notify_and_restore_focus`:
      - `webview.window().hwnd()` で取得した `HWND` に対し Win32 `SetForegroundWindow`（`user32.dll`）を呼び、`let _ = webview.window().set_focus();` と `let _ = webview.set_focus();` を実行した上で共通の `dispatch_save_dialog_event` を呼ぶ。
  - Windows ユニットテスト（`#[cfg(windows)]`）:
    - `check_destination_writable_preserves_readonly_files_and_rejects_dirs_on_windows`: 新規作成可能パス（プローブ残存なし）、読取専用ファイル（`permissions.set_readonly(true)` 後の拒否と既存バイト完全保全）、ディレクトリ拒否、空パス拒否を検証。

- `crates/desktop/src/main.rs`
  - `#[cfg(target_os = "windows")]` の `on_download`:
    - `fixture_downloads` が `Some(directory)` の場合は既存の固定保存ロジック（`terminal-webview-smoke.py` 用）を維持。
    - `fixture_downloads` が `None` の場合は `let origin = download_session.origin.lock().unwrap().clone();` を取得して `save_dialog::handle_download_event(&webview, event, origin.as_ref(), &pending_downloads, smoke)` を返す。
  - `#[cfg(not(any(target_os = "linux", target_os = "windows")))]` は既存の `fixture_downloads` 経路を維持（`allow(dead_code)` の条件を `not(any(target_os = "linux", target_os = "windows"))` に更新）。

## 2. 検証設計（Windows ユニット・E2E smoke・Linux 非退行）

- **Windows MSVC ビルド＆ユニットテスト**: `cargo.exe build -p ts5250-desktop --offline --locked` および `cargo.exe test -p ts5250-desktop --offline --locked`（警告ゼロ・Windows `check_destination_writable` テスト合格）。
- **Windows 実 OS E2E smoke（`scripts/save-dialog-windows-smoke.py`）**:
  - Native Windows Python（`py -3 -I`、stdlib のみ、Node.js 非依存 PATH: `node`/`npm`/`bun` 不在を事前検証）から、ビルド済み未改造の `ts5250-desktop.exe` を `--web-root <fixture> --state-dir <tmp> --smoke-test`（`--fixture-downloads` なし）で起動する。
  - Linux 版 `scripts/save-dialog-linux-smoke.py` と同等の HTML/JS フィクスチャ（`#term-input`, `ts5250:save-dialog` イベント記録, `Ctrl+1`=`existing.txt`, `Ctrl+2`=`saved.txt` かつ本文は `'PAYLOAD:' + input.value`, `Ctrl+3`=`readonly.txt`, `Ctrl+4`=`report.json`）を使い、Win32 `ctypes`（`user32.dll`）で実ウィンドウ・実 OS 保存ダイアログ（クラス `#32770`・タイトル `"保存先を選択"`）を操作する:
    1. **取消（`existing.txt`）**: `Ctrl+1` で保存ダイアログを開き、ファイル名欄へ `<save_dir>\existing.txt` を入力して `IDCANCEL` で閉じる → `save-dialog` イベント `status == "cancelled"`、`existing.txt` のバイト列完全一致、フォーカス復帰後に打鍵 `"AB"` が `#term-input` へ入る。
    2. **確定（`saved.txt`）**: `Ctrl+2` で保存ダイアログを開き、ファイル名欄へ `<save_dir>\saved.txt` を入力して `IDOK` で確定 → `save-dialog` イベント `status == "saved"`、`saved.txt` の内容が `"PAYLOAD:AB"`、フォーカス復帰後に打鍵 `"CD"` が `#term-input` へ入る。
    3. **読取専用失敗（`readonly.txt`）**: 事前に `readonly.txt` に `FILE_ATTRIBUTE_READONLY`（`os.chmod(..., stat.S_IREAD)`）を設定し、`Ctrl+3` で保存ダイアログを開いて `<save_dir>\readonly.txt` を選択し `IDOK` → `save-dialog` イベント `status == "failed"`、`readonly.txt` のバイト列完全一致、フォーカス復帰後に打鍵 `"EF"` が `#term-input` へ入る。
    4. **レポート確認（`report.json`）**: `Ctrl+4` で保存ダイアログを開き `<save_dir>\report.json` を確定 → `inputValue == "ABCDEF"`、`activeId == "term-input"`、`events` が `[cancelled("保存をキャンセルしました"), saved("保存しました"), failed("保存先へ書き込めません")]` であり、いずれの通知にも実パスやユーザー名が含まれないことを検証。
    5. **終了**: `CTRL_BREAK_EVENT` で `ts5250-desktop.exe` を正常終了（exit 0）させ、一時ディレクトリの読取専用属性を解除して清掃。
  - `--rounds 2`（既定 2 ラウンド連続実行）で安定性を確認する。
- **Linux 非退行＆全体 smoke**: Linux 側で `cargo test -p ts5250-desktop --offline --locked`、既存 `scripts/save-dialog-linux-smoke.py`、および `DISPLAY=:98 aidev smoke` を実行して非退行を確認する。

## 3. AC トレーサビリティ

- AC1 → §1 `crates/desktop/src/main.rs` `on_download`（Windows `fixture_downloads == None` 分岐）+ `crates/desktop/src/save_dialog.rs` `handle_download_event`（`policy::allowed_download` + `GetSaveFileNameW`）
- AC2 → §1 `save_dialog.rs` 取消分岐（`"cancelled"` / `"保存をキャンセルしました"` + `notify_and_restore_focus`）+ §2 `scripts/save-dialog-windows-smoke.py` シナリオ 1
- AC3 → §1 `save_dialog.rs` 確定・`Finished(success=true)` 分岐（`"saved"` / `"保存しました"` + `notify_and_restore_focus`）+ §2 `scripts/save-dialog-windows-smoke.py` シナリオ 2
- AC4 → §1 `save_dialog.rs` `check_destination_writable` 非破壊拒否（`"failed"` / `"保存先へ書き込めません"` + `notify_and_restore_focus`）+ §1 Windows ユニットテスト + §2 `scripts/save-dialog-windows-smoke.py` シナリオ 3・4
- AC5 → §2 Windows MSVC build/test + `scripts/save-dialog-windows-smoke.py` 2 ラウンド連続合格 + Linux 非退行 + `DISPLAY=:98 aidev smoke`
