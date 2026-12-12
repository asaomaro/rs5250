# Design — `20261212-native-resource-benchmark-windows`

## 1. Windows 全プロセスツリー資源計測ハーネス（`scripts/native-resource-benchmark-windows.py`）(AC1)
- native Windows Python（`C:\Windows\py.exe -3 -I`）から実行する Python 3 標準ライブラリ + Win32 `ctypes` スクリプト。
- 引数:
  - `--desktop`: 既定 `Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug" / "ts5250-desktop.exe"`
  - `--server`: 既定 `Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug" / "ts5250-server.exe"`（各ラウンド開始時の `account-init` 初期化に使用）
  - `--web-root`: 既定 `ROOT / "ui" / "dist"`（既存 Vue.js ビルド資産）
  - `--idle-rounds` (既定 3), `--active-rounds` (既定 2), `--long-run-rounds` (既定 2), `--long-run-cycles` (既定 5)
- 環境分離:
  - `PATH` を `C:\Windows\System32;C:\Windows` へ固定し、`shutil.which` で `node` / `npm` / `npx` が存在しないことを事前検証する（`no_node_path: true`）。
  - `TS5250_STATE_KEY`, `AS400`, `PUB400`, `SECRET` を含む環境変数は継承しない。
- プロセスツリー計測（Win32 `ctypes`）:
  - `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` で全プロセスの `(pid, ppid, exe_name, cntThreads)` を取得し、`root_pid` の全子孫（`ts5250-desktop.exe` + 全 `msedgewebview2.exe`）を走査する。
  - 各 PID に対して `GetProcessMemoryInfo`（`WorkingSetSize`, `PrivateUsage`）、`GetProcessHandleCount`、`GetProcessTimes`（`creation_time`）を取得し、`process_count`, `working_set_kb`, `private_bytes_kb`, `handle_count`, `thread_count`, `by_exe`（プロセス名別件数・メモリ・ハンドル）を集計する。
  - 観測した全 `(pid, creation_time)` を `observed` 集合へ記録し、クリーン終了（`CREATE_NEW_PROCESS_GROUP` + `CTRL_BREAK_EVENT` → `ctrlc` ハンドラ → `handle.exit(0)` → 終了コード 0）後に最大 15 秒以内で全プロセス終了（`residual_processes == 0`）および HTTP 待受け閉鎖（`connect_ex != 0`）を検証する。

## 2. 3 シナリオの反復計測設計 (AC2, AC3, AC4)
- Linux 版（`scripts/native-resource-benchmark-linux.py`）と同一の合成ホスト（5250 / TN3270 / VT / 5250 SCS プリンター）および HTTP 操作手順を実行する:
  - **`idle`（既定 3 ラウンド、AC2）**: `account-init` → `ts5250-desktop.exe --web-root ui\dist --accounts --state-dir <state> --smoke-test` → `server-ready` / `vue-ready` / `vue-ui (role=guest)` の時刻取得 → 到達直後サンプル → 5 秒待機後サンプル → `CTRL_BREAK_EVENT` クリーン終了（終了コード 0）→ HTTP 閉鎖・残存プロセス 0 確認。
  - **`active`（既定 2 ラウンド、AC3）**: 5250 表示（2 フィールド `commit_draft` + Enter）＋ 5250 SCS プリンター（プレビュー + ファイル取得 + `decision: written`）を同時操作 → 操作中サンプル → 明示切断（`DELETE /api/terminals/{h}`, `DELETE /api/printers/{h}`）＋ログアウト（`DELETE /api/access/sessions/current`）→ 2 秒静定後サンプル → 全合成ホスト EOF 確認 → `WM_CLOSE` 終了・残存プロセス 0 確認。
  - **`long-run`（既定 2 ラウンド × 5 サイクル × 4 系統 = 各ラウンド 20 セッション、計 40 セッション、AC4）**: ログイン直後の基準サンプル → 5 サイクル連続で 5250 / TN3270 / VT / 5250 SCS プリンターを開閉・操作し各サイクル後にサンプル → ログアウト → 5 秒静定後サンプル → 全合成ホスト EOF 確認 → 親プロセス（`ts5250-desktop.exe`）のサイクル 1→5 ハンドル純増および 5 秒静定後ハンドル増が有界（`<= +64` ハンドル以内、全プロセスツリーの値も併せて記録）であることを検証 → `WM_CLOSE` 終了・残存プロセス 0 確認。

## 3. 運用条件文書・証跡・独立最終レビュー・台帳更新 (AC5)
- `docs/reference/native-resource-operations-windows.md` を作成し、Windows OS バージョン・CPU・バイナリプロファイル・Node なし PATH・WebView2 プロセスツリー内訳・全 3 シナリオの全ラウンド実測表・Windows 実運用目標（起動時間・メモリ目安・ハンドル回収・終了時回収）・制約および未確認範囲（debug ビルド・合成ホスト対向・実機長時間運転未実施）を記録する。
- バイナリ SHA-256 と実行結果を `task-results.md` / `test-result.md` へ記録し、独立最終レビュー承認後に前回スナップショット `docs/migration/snapshots/before-20261212-resource-benchmark-windows.json` を保存して `docs/migration/progress.json` の `T6.idle-windows`, `T6.active-windows`, `T6.long-run-windows` を受入済みへ更新し、`migration-progress.py --write`/`--check` と `test_migration_progress.py` を通過させる。

## 4. 要件（AC）との対応
- AC1 → 1 節（Win32 `ctypes` 全プロセスツリー計測・Node なし PATH・`WM_CLOSE` 終了・残存 0 検査）
- AC2 → 2 節 `idle`（3 ラウンド）
- AC3 → 2 節 `active`（2 ラウンド）
- AC4 → 2 節 `long-run`（2 ラウンド × 5 サイクル × 4 系統）
- AC5 → 3 節（`docs/reference/native-resource-operations-windows.md`・証跡・独立最終レビュー・`progress.json` 更新）
