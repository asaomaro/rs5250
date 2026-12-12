# Requirements — `20261212-native-save-dialog-linux`

## 目的
移行進捗台帳（`docs/migration/progress.json`）の `T5.save-dialog-linux`（`linux x86_64`, 重み `1/15`: 「保存ダイアログを確定・取消して入力へ戻る」）を受入基準まで実装・検証する。
Linux ネイティブ Tauri デスクトップアプリ（`crates/desktop`）において、WebView からのファイル保存（`DownloadEvent::Requested`）時に実 OS の GTK3 保存先選択ダイアログ（`GtkFileChooserDialog`, `Action::Save`）を開き、確定保存・既存ファイル保全を伴う取消・書込み不可時の失敗通知・ダイアログ終了後の入力フォーカス復帰を確実に成立させる。

## 対象範囲
1. **実 OS 保存ダイアログの起動と安全境界（`crates/desktop` Linux）**:
   - `DownloadEvent::Requested` で同一オリジンまたは `blob:` URL のみを許可し、外部オリジンからのダウンロードは拒否する。
   - 実 OS の GTK3 `FileChooserDialog`（`Save`）を親ウィンドウに紐づけて表示し、安全な既定ファイル名（パス区切り等を除去したベース名）を提示する。
   - 既存の Windows 向け `--smoke-test` 固定ダウンロード先動作や他の `native-smoke.py` シナリオを壊さない。
2. **確定・取消・失敗通知と既存ファイル保全**:
   - **確定（Accept）**: 選択先へ保存を完了し、WebView へ保存完了を通知する。
   - **取消（Cancel / Escape / 閉じる）**: ダウンロードを中止し（`return false`）、既存ファイルを 1 バイトも変更・切り詰めず保全する。WebView へ取消を通知する。
   - **書込み失敗（読取専用ディレクトリ・読取専用既存ファイル・WebKit 完了失敗）**: 既存ファイルを保全したまま失敗を検出し、実パスや秘密を含まない固定日本語メッセージで WebView へ失敗通知する。
3. **入力フォーカス復帰**:
   - 確定・取消・失敗のいずれの終了経路でも、GTK ウィンドウおよび WebView の OS フォーカスを復帰させ、WebView 内の入力要素へフォーカスを戻して直ちにキーボード入力を継続できる。
4. **実 OS X11/GTK3 結合検証（Linux x86_64）**:
   - Xvfb (`DISPLAY=:98`) 上で実 `ts5250-desktop` バイナリ（Node 非依存 PATH）を起動し、実 GTK3 保存ダイアログを X11 入力で操作して、取消（既存ファイル保全＋フォーカス復帰）・確定（ファイル保存＋内容一致＋フォーカス復帰）・書込み失敗（既存ファイル保全＋失敗通知＋フォーカス復帰）をすべて確認する。

## 対象外（未検証として明記）
- Windows 実 OS 保存ダイアログ（`T5.save-dialog-windows`）
- macOS（`T5.macos-scope`）
- 実 IBM i ホスト接続・OS IME 入力

## 受け入れ基準（AC）
- [ ] AC1: （実 OS 保存ダイアログと安全境界）Linux `ts5250-desktop` の `on_download` が同一オリジンおよび `blob:` ダウンロードに対して実 OS の GTK3 `FileChooserDialog` (`Save`) を開き、外部オリジンを拒否し、既定ファイル名からパス要素を除去する。
- [ ] AC2: （取消・失敗時の既存ファイル保全と固定失敗通知）ダイアログ取消時および書込み不可（読取専用ディレクトリ／読取専用既存ファイル）時に、既存ファイルが 1 バイトも変更されず保全され、書込み不可時は実パスを含まない固定日本語メッセージで WebView へ失敗通知される。
- [ ] AC3: （確定保存と全経路の入力フォーカス復帰）ダイアログ確定時に選択先へファイルが正しく書き込まれ、確定・取消・失敗の全 3 経路でダイアログ閉鎖後に WebView および入力要素へフォーカスが復帰し、後続のキーボード入力を受け付けられる。
- [ ] AC4: （実 Linux X11 結合検証・Node 非依存・台帳更新）Node なし PATH で実 `ts5250-desktop` と実 GTK3 保存ダイアログを駆動する結合試験（`scripts/save-dialog-linux-smoke.py`）、`cargo test -p ts5250-desktop --offline --locked`、`DISPLAY=:98 aidev smoke` を通過し、独立最終レビュー後に `T5.save-dialog-linux` を受入済みへ更新する。
