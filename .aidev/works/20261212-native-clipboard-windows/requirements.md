# Requirements — `20261212-native-clipboard-windows`

## 目的
移行進捗台帳（`docs/migration/progress.json`）の Windows x86_64 クリップボード貼付け経路（`T5.clipboard-windows`）について、合成 JS `paste` イベントではなく **Windows 実 OS クリップボード（Win32 `OpenClipboard` / `SetClipboardData(CF_UNICODETEXT)`）** へ設定した文字列を、実 Windows WebView2（`ts5250-desktop.exe`）上の VT 端末へ `Ctrl+V` で貼り付け、本文・予約キー送信・通常終了まで一連に検証して受入を完了する。

## 対象範囲
- 対象経路: `T5.clipboard-windows`（重み `1/15`）
- 対象 OS / アーキテクチャ: Windows x86_64 MSVC（`x86_64-pc-windows-msvc`）
- 新規作成・更新対象:
  - `scripts/native-clipboard-windows.py`（native Windows Python `py -3 -I`、Python 3 標準ライブラリ + Win32 `ctypes` のみ）
  - `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/before-20261212-clipboard-windows.json`
- 対象外:
  - 実 IBM i / 実 SSH・Telnet サーバー接続
  - OS IME 変換入力（`T5.ime-windows`）
  - 画像やリッチテキスト形式のクリップボード貼付け

## 受け入れ基準（AC）

- [ ] AC1: （Windows 実 OS クリップボード設定と復元）Python 3 標準ライブラリ + Win32 `ctypes` のみを用いる `scripts/native-clipboard-windows.py` により、既存の Windows クリップボード内容を退避・復元（`finally`）しつつ、`OpenClipboard` / `EmptyClipboard` / `SetClipboardData(CF_UNICODETEXT)` でテスト文字列を実 OS クリップボードへ設定し、`GetClipboardData(CF_UNICODETEXT)` で設定一致を確認できること。
- [ ] AC2: （実 WebView2 VT 端末への OS クリップボード貼付け・本文検証）Node なし PATH（`C:\Windows\System32;C:\Windows`）で起動した `ts5250-desktop.exe`（実 WebView2）から合成 VT ホスト（bracketed paste モード `ESC[?2004h` 通知）へ接続し、WebView2 フォーカス状態のまま実 OS クリップボードから `Ctrl+V` 貼付け（CDP `Input.dispatchKeyEvent` `commands: ["paste"]` により Chromium が実 Win32 クリップボードを直接読み取る経路）を実行し、合成 VT ホストが bracketed paste 境界（`ESC[200~` + 本文 + `ESC[201~`）付きで実 OS クリップボード本文を受信すること。
- [ ] AC3: （予約キー・切断・通常終了・2 回連続通過）同一セッション上で貼付け後に予約キー（矢印キー・`Enter` 等）が合成 VT ホストへ到達することを確認し、明示切断および `CTRL_BREAK_EVENT` 通常終了（終了コード 0、HTTP 待受け閉鎖、ホスト EOF）までを 2 ラウンド連続で通過すること。
- [ ] AC4: （非回帰・証跡・独立最終レビュー・台帳更新）`DISPLAY=:98 aidev smoke` が回帰なく通過し、対象 HEAD・バイナリ SHA-256・検証コマンド・出力・未確認範囲を `task-results.md` / `test-result.md` へ記録し、独立最終レビュー承認後に前回スナップショットを保存して `docs/migration/progress.json` の `T5.clipboard-windows` を受入済みへ更新し、`migration-progress.py --write` / `--check` および `test_migration_progress.py` を通過させること。
