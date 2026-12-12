# Research — `20261212-native-save-dialog-linux`

## 既存資産の直接確認結果
1. **`crates/desktop/src/main.rs:399-418`**:
   - 現行 `on_download` は `smoke && cfg!(windows)` の `fixture_downloads` 時のみ保存先を上書きしており、Linux 通常・smoke 実行時はそのまま `return true` で WebKitGTK 既定へ流しているため、OS 保存ダイアログ・取消・失敗通知・フォーカス復帰が未実装。
2. **`crates/desktop/src/policy.rs`**:
   - `policy::allowed(url, server)` が `userinfo` を拒否し、`tauri://localhost` と所有サーバー `origin` のみを許可している。ダウンロード許可も同水準で同一オリジンおよび同一オリジン `blob:` URL に限定できる。
3. **オフライン依存 (`Cargo.lock`)**:
   - `gtk 0.18.2` は既に `tauri 2.12.5` の依存として `Cargo.lock` とローカルキャッシュに存在する。`[target.'cfg(target_os = "linux")'.dependencies]` に `gtk = "0.18"` を追加するだけでオフラインビルド可能（外部ネットワーク・新規未導入 crate 不要）。
4. **Linux 実 OS GUI 検証環境**:
   - Xvfb (`DISPLAY=:98`) と X11/Xtst（`scripts/scs-html-native.py` で実証済み）により、実 GTK3 `GtkFileChooserDialog` をキーボード（Escape / Return / ファイル名入力）で直接操作し、実ファイル生成・既存ファイル保全・WebView へのフォーカス復帰を検証できる。
