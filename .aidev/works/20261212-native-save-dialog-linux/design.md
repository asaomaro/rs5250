# Design — `20261212-native-save-dialog-linux`

## 1. 方針
- Linux デスクトップ (`crates/desktop`) の `on_download` で実 OS の GTK3 `gtk::FileChooserDialog` (`FileChooserAction::Save`) を直接起動し、テスト専用バイパスを持たない。
- 既存の `crates/desktop/Cargo.toml` に `[target.'cfg(target_os = "linux")'.dependencies]` として `Cargo.lock` 導入済みの `gtk = "0.18"` のみを追加する（新規外部 crate なし、Node 実行依存なし）。
- すべての WebView 通知・stdout/stderr ログから実パス・ホスト名・資格情報・ファイル本文を排除し、固定分類と固定日本語メッセージのみを扱う。

## 2. 安全境界とヘルパー設計（`crates/desktop/src/policy.rs` + `crates/desktop/src/save_dialog.rs`）

### 2.1 ダウンロード URL 検証（`crates/desktop/src/policy.rs`）
- `pub fn allowed_download(url: &Url, server: Option<&Url>) -> bool`:
  - `url.scheme() == "blob"` の場合: `Url::parse(url.path())` を解析し、ネスト `blob:blob:` を防ぐため `matches!(inner.scheme(), "http" | "https")` かつ `inner.username().is_empty() && inner.password().is_none()` かつ `server.is_some_and(|s| inner.scheme() == s.scheme() && inner.origin() == s.origin())` のときのみ `true`。
  - それ以外の場合: `url.username().is_empty() && url.password().is_none()` かつ `server.is_some_and(|s| url.origin() == s.origin())` のときのみ `true`（外部オリジン、`file:`、`javascript:`、`data:` 等はすべて拒否）。

### 2.2 既定ファイル名サニタイズと書込み可能性事前検査（`crates/desktop/src/save_dialog.rs`）
- `pub fn sanitize_filename(path: &Path) -> String`:
  - `path.file_name()` を `to_string_lossy()` で文字列化し、制御文字・`/`・`\` を除去して前後空白をトリムする。空または `.` / `..` なら `"download"` を返す（最大 128 文字）。
- `pub fn check_destination_writable(path: &Path) -> Result<(), &'static str>`:
  - **既存ファイルを 1 バイトも変更・切り詰めない検査**:
    - 対象がディレクトリなら `Err("保存先へ書き込めません")`。
    - 対象が存在する場合: `OpenOptions::new().write(true).open(path)`（`truncate(false)`）が成功するかだけを確認し、失敗（読取専用ファイル・権限なし）なら `Err("保存先へ書き込めません")` を返す。既存ファイルの内容・更新時刻は変更しない。
    - 対象が存在しない場合: 親ディレクトリの存在とディレクトリ種別を確認し、親ディレクトリ内に一意な一時検証ファイル（`create_new(true)`）を作成して即削除できるかを確認する。失敗（読取専用ディレクトリ等）なら `Err("保存先へ書き込めません")` を返す。

### 2.3 Linux GTK3 保存ダイアログとフォーカス復帰（`crates/desktop/src/save_dialog.rs` + `crates/desktop/src/main.rs`）
- 受理済みダウンロード追跡: `Arc<AtomicUsize>`（`pending_downloads`）を持ち、`DownloadEvent::Requested` が `true` を返したときだけインクリメントする。`wry` では `on_download` が `false` を返すと `download.cancel()` により後続の `DownloadEvent::Finished { success: false }` が発火するため、`Finished` 側で `pending_downloads` が 0 なら通知せず無視し、`"cancelled"` や拒否メッセージを `"failed"` で上書きしない。
- `#[cfg(target_os = "linux")]` の `on_download` 処理:
  - **`DownloadEvent::Requested { url, destination }`**:
    1. `policy::allowed_download(url, origin.as_ref())` を検証。不可なら `notify_and_restore_focus(&webview, "failed", "この保存要求は許可されていません", smoke)` を送り `return false`。
    2. 親 `gtk::ApplicationWindow`（`webview.window().gtk_window().ok()`）に紐づけた `gtk::FileChooserDialog::with_buttons(Some("保存先を選択"), parent.as_ref(), gtk::FileChooserAction::Save, &[("キャンセル", gtk::ResponseType::Cancel), ("保存", gtk::ResponseType::Accept)])` を生成し、`dialog.set_modal(true)` および `dialog.set_do_overwrite_confirmation(false)` を明示設定する。
    3. 初期フォルダは `destination.parent()` が既存ディレクトリならそれを優先し（`XDG_DOWNLOAD_DIR` を尊重）、そうでなければ `std::env::current_dir()` を設定する。`dialog.set_current_name(&sanitize_filename(destination))` を設定する。
    4. `let response = dialog.run(); let chosen = dialog.filename(); dialog.hide(); unsafe { dialog.destroy(); }` により、フォーカス復帰前にモーダルダイアログを同期的に破棄する。
    5. 分岐:
       - `response != gtk::ResponseType::Accept` または `chosen.is_none()`:
         - `notify_and_restore_focus(&webview, "cancelled", "保存をキャンセルしました", smoke)`
         - `return false`（WebKitGTK はダウンロードを中止し既存ファイルに触れない）。
       - `chosen = Some(path)`:
         - `check_destination_writable(&path)` が `Err(msg)`:
           - `notify_and_restore_focus(&webview, "failed", msg, smoke)`
           - `return false`（既存ファイルは未変更のまま保全）。
         - `Ok(())`:
           - `*destination = path;`
           - `pending_downloads.fetch_add(1, Ordering::SeqCst);`
           - `return true`（WebKitGTK が保存を実行し、完了時に `DownloadEvent::Finished` が発火する。なお `wry` は `allow-overwrite` 既定 `false` のため、書込み可能な既存ファイル上書き時は WebKitGTK 側が `Finished { success: false }` で既存ファイルを保全したまま失敗通知へ合流する）。
  - **`DownloadEvent::Finished { success, .. }`**:
    - `pending_downloads` を CAS でデクリメントできた場合のみ処理（0 なら取消/拒否由来の後続イベントとして無視）:
      - `success == true`: `notify_and_restore_focus(&webview, "saved", "保存しました", smoke)`
      - `success == false`: `notify_and_restore_focus(&webview, "failed", "保存に失敗しました", smoke)`
- **`notify_and_restore_focus(webview, status, message, smoke)`**:
  - OS 側フォーカス復帰: Linux では `if let Ok(win) = webview.window().gtk_window() { win.present(); }` に続けて `let _ = webview.set_focus();` を呼ぶ。
  - WebView 内通知＆フォーカス復帰（`webview.eval(...)`）:
    - `window.dispatchEvent(new CustomEvent('ts5250:save-dialog', { detail: { status, message } }))` を発火（実パスやホスト名は一切含めない）。
    - 可視の編集可能入力要素（`input.grid-input:not([readonly]), input:not([type="hidden"]):not([disabled]):not([readonly]), textarea:not([disabled]):not([readonly])`）へ `focus()` を戻す。
    - `smoke` 時は `println!("{}", serde_json::json!({"event":"save-dialog","status":status}))` を出力する（パス・本文は一切出力しない）。

## 3. 検証計画
- **T1（`crates/desktop` 実装 + 単体試験）**:
  - `policy::allowed_download`（同一オリジン、`blob:` 同一オリジン、`blob:blob:` 拒否、`blob:` 異オリジン、`userinfo` 付き、`file:`/`https:` 拒否）。
  - `save_dialog::sanitize_filename`（パス区切り・`..`・制御文字・空白のみ・空文字の無害化）。
  - `save_dialog::check_destination_writable`（書込み可能先、読取専用ファイルが 1 バイトも変更されず拒否されること、読取専用ディレクトリが拒否されること）。
  - `cargo test -j 2 -p ts5250-desktop --offline --locked` + `cargo build -j 2 -p ts5250-desktop --offline --locked` + T1 独立 `taskcheck`。
- **T2（Linux 実 X11/GTK3 結合試験 `scripts/save-dialog-linux-smoke.py` + `aidev smoke`）**:
  - Xvfb (`DISPLAY=:98`) 上で Node なし PATH（`XDG_DOWNLOAD_DIR` / `HOME` を一時作業ディレクトリへ向け、非 root UID で実行）にて実 `ts5250-desktop` バイナリを起動（一時 HTML 資産に編集可能 `<input id="term-input">` と同オリジン `blob:` 保存ボタンおよび `ts5250:save-dialog` 受信表示を配置）。
  - X11/Xtst で実キーボード入力を送り、以下 3 経路を実 OS GTK3 保存ダイアログで連続検証:
    1. **取消＋既存ファイル保全＋フォーカス復帰**: `existing.txt`（既知バイト列）を配置し、`download="existing.txt"` で保存ダイアログ起動 → X11 で `Escape` 送信（取消） → `status=cancelled` 受信（`failed` による上書きなし）、`existing.txt` のバイト列・SHA-256 完全一致、入力欄へフォーカス復帰し X11 実打鍵 `"AFTER_CANCEL"` が入力されることを確認。
    2. **確定保存＋フォーカス復帰**: `download="saved.txt"` で保存ダイアログ起動 → X11 で `Return`（確定） → `status=saved` 受信、`saved.txt` が期待内容で生成、入力欄へフォーカス復帰し X11 実打鍵 `"AFTER_SAVE"` が入力されることを確認。
    3. **書込み失敗通知＋既存ファイル保全＋フォーカス復帰**: 読取専用ファイル `readonly.txt`（`chmod 0444`, 既知バイト列）を配置し、`download="readonly.txt"` で保存ダイアログ起動 → X11 で `Return` → `status=failed` と固定日本語メッセージ（実パス非含有）受信、`readonly.txt` のバイト列完全一致、入力欄へフォーカス復帰し X11 実打鍵 `"AFTER_FAIL"` が入力されることを確認。
  - `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検。
  - 備考: `scripts/native-smoke.py` はダウンロードを発火しないため非干渉（`scripts/terminal-webview-smoke.py` は `aidev smoke` 対象外・別経路）。
- **T3（独立最終レビュー・台帳更新）**:
  - 独立最終 `review` → `docs/migration/snapshots/before-20261212-save-dialog-linux.json` 保存 → `docs/migration/progress.json` の `T5.save-dialog-linux` を受入済みへ更新 → `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`。
