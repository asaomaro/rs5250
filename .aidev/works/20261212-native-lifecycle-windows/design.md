# Design — `20261212-native-lifecycle-windows`

## 1. Windows ライフサイクル結合検証スクリプト（`scripts/native-lifecycle-windows.py`）(AC1〜AC4)
- native Windows Python（`C:\Windows\py.exe -3 -I`）から実行する Python 3 標準ライブラリのみのスクリプト。
- 引数:
  - `--desktop`: 既定 `Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug" / "ts5250-desktop.exe"`
  - `--server`: 既定 `Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug" / "ts5250-server.exe"`（各ラウンド開始時の `account-init` に使用）
  - `--web-root`: 既定 `ROOT / "ui" / "dist"`（既存 Vue.js ビルド資産）
  - `--rounds`: 既定 `2`
- 環境分離: `PATH` を `C:\Windows\System32;C:\Windows` へ固定し、`shutil.which` で `node` / `npm` / `npx` が存在しないことを確認。秘密系環境変数は継承しない。
- プロセス制御:
  - `DesktopProcess`: `CREATE_NEW_PROCESS_GROUP` で起動。
  - 通常終了: `send_signal(signal.CTRL_BREAK_EVENT)` → `wait(timeout=15)` → 終了コード `0` を確認。
  - クラッシュ模擬: `process.kill()`（Win32 `TerminateProcess`）→ `wait(timeout=15)` → 非ゼロ終了を確認。
- 4 フェーズ（各ラウンド独立した一時 `--state-dir` で実行）:
  1. **Phase 1（AC1）**: `account-init` 後、`ts5250-desktop.exe --web-root ui\dist --accounts --state-dir <state> --smoke-test` を起動し `server-ready` / `vue-ready` / `vue-ui (role=guest)` を確認 → ログイン → `primary`/`main` 登録 → 合成 5250 接続・初期画面受信 → `CTRL_BREAK_EVENT` 通常終了（終了コード 0）→ HTTP 待受け閉鎖 + ホスト TCP EOF。
  2. **Phase 2（AC2）**: 同一 `--state-dir` で再起動し `primary`/`main` 復元と 5250 接続を確認 → 同一 `--state-dir` で 2 台目の `ts5250-desktop.exe` を起動 → `settings.lock` 排他により `status-visible` 表示（`server-ready` 未発火、プロセス生存中）→ 2 台目を通常終了 → 1 台目の `/healthz` (`200 ok`) と接続中 5250 端末（`state == "open"`）が継続していることを確認。
  3. **Phase 3（AC3）**: 1 台目へ `after-crash`/`secondary` を追加保存した直後に `process.kill()` で強制終了 → HTTP 待受け閉鎖 + ホスト TCP EOF → 同一 `--state-dir` で 3 台目を起動し、`primary` + `after-crash` の両システムと `main` + `secondary` の両セッションが復元されていることを確認 → `secondary` へ接続して `commit_draft`（`AB` / `XY` + Enter `0xF1`）を送信し、合成ホストでの `0xF1` + EBCDIC `AB`/`XY` 受信を確認 → 通常終了・HTTP 閉鎖・ホスト EOF。
  4. **Phase 4（AC4）**: `early-exit`（`window-ready` 直後の通常終了・待受け閉鎖）および `missing-assets`（存在しない `--web-root` で `status-visible` かつ `server-ready` 未発火のまま通常終了）を実行。上記 Phase 1〜4 を 2 ラウンド連続で通過させる。

## 2. 証跡・独立最終レビュー・台帳更新 (AC5)
- 対象 HEAD・バイナリ SHA-256・検証コマンド・2 ラウンド分の JSON 出力・未確認範囲を `task-results.md` / `test-result.md` へ記録し、独立最終レビュー承認後に前回スナップショット `docs/migration/snapshots/before-20261212-lifecycle-windows.json` を保存して `docs/migration/progress.json` の `T5.lifecycle-windows` を受入済みへ更新し、`migration-progress.py --write`/`--check` と `test_migration_progress.py` を通過させる。

## 3. 要件（AC）との対応
- AC1 → 1 節 Phase 1
- AC2 → 1 節 Phase 2
- AC3 → 1 節 Phase 3
- AC4 → 1 節 Phase 4（2 ラウンド連続）
- AC5 → 2 節（証跡・独立最終レビュー・台帳更新）
