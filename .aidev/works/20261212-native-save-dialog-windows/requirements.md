# Requirements: Windows実OS保存ダイアログ（T5.save-dialog-windows）

## 目的

Windows native 版 `ts5250-desktop.exe`（WebView2）において、実 OS の保存ダイアログ（Win32 `comdlg32.dll` `GetSaveFileNameW`）による保存先選択、既存ファイルを保全する取消、書込不可保存先に対する非破壊チェック、各結果の固定日本語通知（実ファイルパス・ユーザー名を含まない）、およびダイアログ終了後の主ウィンドウ・入力要素へのフォーカス復帰を実装し、実 OS 上の結合検証により `T5.save-dialog-windows`（`1/15`）を受入可能にする。

## スコープ

- 対象経路: `T5.save-dialog-windows`（`windows x86_64`, 重み `1/15`）
- 対象コンポーネント:
  - `crates/desktop/src/save_dialog.rs`: Windows 向け `handle_download_event`・`notify_and_restore_focus`・Windows 向け `check_destination_writable` ユニットテスト
  - `crates/desktop/src/main.rs`: Windows 側 `on_download` 結線（`--fixture-downloads` 指定時は既存の固定保存経路を維持し、通常実行時は `save_dialog::handle_download_event` を呼ぶ）
  - `scripts/save-dialog-windows-smoke.py`: Node.js 非依存 PATH 上で実 `ts5250-desktop.exe`（WebView2）＋実 Win32 保存ダイアログを起動し、取消・確定・読取専用失敗・フォーカス復帰・パス非漏洩を検証する E2E smoke スクリプト
- 非対象（本 work では変更・主張しない）:
  - Linux GTK3 保存ダイアログ（既存の非退行のみ確認）
  - macOS 保存ダイアログ（`T5.macos-scope`）
  - 印刷ダイアログ（`T5.print-windows`）・OS IME（`T5.ime-windows`）・実 IBM i ホスト接続
  - 既存 Vue UI（`ui/src`）の再発明や旧版互換層の追加

## 受け入れ基準

- [ ] AC1: Windows 版 `ts5250-desktop.exe` の通常実行時（`--fixture-downloads` 未指定）に `on_download` が所有サーバーの同一オリジンおよび同一オリジン `blob:` のみを許可し（`policy::allowed_download`）、実 Win32 保存ダイアログ（`GetSaveFileNameW`、タイトル `"保存先を選択"`）を表示する。`--fixture-downloads` 指定時は既存の固定保存動作を維持し `terminal-webview-smoke.py` を壊さない。
- [ ] AC2: 保存ダイアログで取消したとき、既存ファイルが 1 バイトも変更・切り詰められず保全され、`ts5250:save-dialog` に `status: "cancelled"` と固定日本語通知（`"保存をキャンセルしました"`、実ファイルパス・ユーザー名を含まない）が配信され、主ウィンドウおよび入力要素へフォーカスが復帰する。
- [ ] AC3: 保存ダイアログで書込可能な保存先を確定したとき、指定先ファイルへ期待内容が書き込まれ、`ts5250:save-dialog` に `status: "saved"` と固定日本語通知（`"保存しました"`、実ファイルパス・ユーザー名を含まない）が配信され、主ウィンドウおよび入力要素へフォーカスが復帰する。
- [ ] AC4: 保存ダイアログで読取専用ファイル（Windows `FILE_ATTRIBUTE_READONLY`）を選択したとき、`check_destination_writable` が既存ファイルを 1 バイトも変更・切り詰めずに拒否し、`ts5250:save-dialog` に `status: "failed"` と固定日本語通知（`"保存先へ書き込めません"`、実ファイルパス・ユーザー名を含まない）が配信され、主ウィンドウおよび入力要素へフォーカスが復帰する。
- [ ] AC5: Windows MSVC の `ts5250-desktop` ビルド・ユニットテスト（Windows 向け `check_destination_writable` を含む）が警告・失敗ゼロで通り、Node.js 非依存 PATH 上の実 Windows 11 WebView2 + 実 Win32 保存ダイアログ E2E smoke（`scripts/save-dialog-windows-smoke.py`）が連続 2 回合格し、Linux 非退行および `DISPLAY=:98 aidev smoke` が通過する。
