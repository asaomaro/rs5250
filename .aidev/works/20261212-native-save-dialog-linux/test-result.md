# Test Result — `20261212-native-save-dialog-linux`

- **対象 HEAD**: `26aaa51` (`feature/native-save-dialog-linux`, T1 `753c468` + T2 `26aaa51`)
- **対象経路**: `T5.save-dialog-linux`（`linux x86_64`, 重み `1/15`）
- **実行環境**: Linux x86_64（`PATH=/no-node-runtime` Node 非依存実行、非 root UID=1000、Xvfb `DISPLAY=:98`、実 GTK3 `FileChooserDialog` + X11/Xtst 実キーボード入力）

## 検証結果
1. `cargo fmt -p ts5250-desktop -- --check`: exit 0
2. `cargo test -j 2 -p ts5250-desktop --offline --locked`: exit 0（4 passed, 0 failed）
   - `policy::tests::only_the_owned_origin_can_replace_the_main_document`
   - `policy::tests::only_owned_origin_and_same_origin_blob_can_download`（同一オリジン・同一オリジン `blob:` 許可、`blob:blob:`・異オリジン・`userinfo`・`file:`/`data:`/`javascript:` 拒否）
   - `save_dialog::tests::sanitize_filename_strips_paths_controls_and_blank_names`
   - `save_dialog::tests::check_destination_writable_preserves_readonly_files_and_rejects_readonly_dirs`（`0444` 読取専用ファイルのバイト列非破壊拒否、`0555` 読取専用ディレクトリ拒否）
3. `cargo build -j 2 -p ts5250-desktop --offline --locked`: exit 0（警告ゼロ）
4. `DISPLAY=:98 /usr/bin/python3 scripts/save-dialog-linux-smoke.py`: exit 0
   - `{"ok": true, "cancel_preserved_existing_and_focused": true, "confirm_saved_and_focused": true, "readonly_failed_preserved_and_focused": true, "no_path_leak": true, "nodefree_desktop": true}`
   - 実 OS GTK3 保存ダイアログ（「保存先を選択」）に対し、取消（`Escape`・`existing.txt` バイト列完全保全・`failed` 上書きなし・フォーカス復帰後 `"cancelok "` 実打鍵）、確定（`Return`・`saved.txt` 生成と内容一致・フォーカス復帰後 `"saveok "` 実打鍵）、書込み失敗（`0444` `readonly.txt` 指定＋`Return`・バイト列完全保全・固定メッセージ `"保存先へ書き込めません"` 実パス非含有・フォーカス復帰後 `"failok"` 実打鍵）を確認
5. `DISPLAY=:98 aidev smoke`: `smoke: pass (exit 0, 19 本)`

## 未検証・対象外範囲
- Windows 実 OS 保存ダイアログ（`T5.save-dialog-windows`）
- macOS（`T5.macos-scope`）
- 実 IBM i ホスト接続・OS IME 入力
