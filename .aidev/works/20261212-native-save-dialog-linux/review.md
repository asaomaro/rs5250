# Review — `20261212-native-save-dialog-linux`

- **独立最終レビュアー**: `354aa00a-17b5-4cb6-8bf6-46b0d32b0bdd`（Independent Final Save Dialog Reviewer, `research`）
- **対象 HEAD**: `26aaa51ac9a96cb010440c9c491bb18e48fc2f01` (`feature/native-save-dialog-linux`)
- **判定**: `VERDICT: APPROVED` (`MUST: 0 / SHOULD: 0 / NIT: 1`)

## タスク点検ログ
- T1 (`c151b396-0cab-4d78-995c-9690582213c2`, `PASS`, SHOULD 1 / NIT 1): Unix 権限テストへ `#[cfg(unix)]`、非 Linux ビルドへ `allow(dead_code)` を反映し再テスト通過。
- cross (`e7b7cddd-7305-400a-bda0-1f806e94d653`, `PASS`, SHOULD 1 / NIT 1): `X11Driver()` を `Popen` 前に移動し、固定日本語メッセージ 3 種の厳密一致検査を追加して再実行通過。

## 確認結果
- **AC1**: `policy::allowed_download`（同一オリジン・同一オリジン `blob:` のみ許可、`blob:blob:`・異オリジン・`userinfo`・他スキーム拒否）、実 GTK3 `FileChooserDialog` (`Save`)、`sanitize_filename` を確認。
- **AC2**: 取消・読取専用失敗での既存ファイルバイト列完全保全、`check_destination_writable` の非破壊検査、実パス・ホスト名・秘密を含まない固定日本語メッセージを確認。
- **AC3**: 確定保存・モーダル同期破棄 (`hide()` + `destroy()`)・`pending_downloads` CAS による取消後 `Finished { success: false }` 上書き防止・全 3 経路の OS/WebView フォーカス復帰と実 X11 打鍵継続を確認。
- **AC4**: Node 非依存 PATH・Xvfb `:98` 実 X11/GTK3 結合試験・`cargo test -p ts5250-desktop` (4/4)・`DISPLAY=:98 aidev smoke` (19 本)・未検証範囲（Windows/macOS/実機/IME）の明記と `AGENTS.md` 遵守を確認。
- **NIT-1**: `test-result.md` の対象 HEAD に T2 コミット `26aaa51` を明記済み。
