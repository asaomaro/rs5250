# Review: 20261212-native-save-dialog-windows

- 判定: **APPROVED**（独立最終レビュー subagent `Independent Final Windows Save Dialog Reviewer` による fresh 検証）
- MUST: 0 件
- SHOULD: 1 件（解消済み）
  - `test-result.md` の `DISPLAY=:98 $AIDEV smoke` 結果欄を `PASS (exit 0, 19/19)` へ反映済み。
- NIT: 2 件（受入妨げなし）
  - `crates/desktop/src/save_dialog.rs` の軽微な rustfmt 差異
  - 文書内での `fixture_downloads` 表記（実体は `--smoke-test` + `<state_dir>/downloads` 存在時の導出）

## 点検要点

- AC1〜AC5 すべて実証拠（Windows MSVC ビルド＆ユニットテスト 4/4、実 Windows 11 WebView2 ＋ 実 Win32 `GetSaveFileNameW` E2E smoke 2/2 ラウンド、Linux 非退行、`aidev smoke` 19/19）で確認。
- Win32 FFI（`OpenFileNameW` レイアウト、UTF-16 NUL 終端、`OFN_OVERWRITEPROMPT` 無効化、`SetForegroundWindow` NULL ガード）の安全性確認。
- Node.js 実行時依存なし・旧版互換層なし・利用者所有ファイル無変更を確認。
