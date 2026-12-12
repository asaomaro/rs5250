# Research — `20261212-native-resource-benchmark-windows`

## 1. 既存 Linux 計測基準（`scripts/native-resource-benchmark-linux.py`）との対応
- Linux 版では `ts5250-desktop` を `--web-root <web> --accounts --state-dir <state> --smoke-test` で起動し、`server-ready` / `authority-ui (role=guest)` のイベント時刻から起動時間を計測し、3 シナリオを実行している:
  1. `idle`（3 ラウンド）: 起動到達 + 5 秒待機 + クリーン終了 + 残存プロセス 0 + HTTP 待受け閉鎖。
  2. `active`（2 ラウンド）: 5250 表示（2 フィールド `commit_draft` + Enter）＋ 5250 SCS プリンター（プレビュー + ファイル取得 + `decision: written`）同時操作、切断、ログアウト、2 秒静定、全合成ホスト EOF、クリーン終了、残存プロセス 0。
  3. `long-run`（2 ラウンド × 5 サイクル × 4 系統 = 各ラウンド 20 セッション、計 40 セッション）: 5250・TN3270・VT・5250 SCS プリンターを 5 サイクル連続開閉し、サイクル間およびログアウト 5 秒静定後の資源回収、全合成ホスト EOF、クリーン終了、残存プロセス 0 を検証。

## 2. Windows 固有のプロセスツリー計測とクリーン終了方式
- **全プロセスツリー集計（Win32 `ctypes` 標準ライブラリのみ）**:
  - `kernel32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` + `Process32FirstW`/`Process32NextW` により全プロセスの `(pid, ppid, exe_name, cntThreads)` を取得し、`root_pid`（`ts5250-desktop.exe`）を根とする子孫ツリー全体（`ts5250-desktop.exe` + 全 `msedgewebview2.exe` プロセス群）を列挙する。
  - 各プロセスに対し `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, False, pid)` を開き、`psapi.GetProcessMemoryInfo`（`PROCESS_MEMORY_COUNTERS_EX`: `WorkingSetSize`, `PrivateUsage`）、`kernel32.GetProcessHandleCount`（ハンドル総数）、`kernel32.GetProcessTimes`（`CreationTime` で PID 再利用を除外した一意識別）を収集する。
  - Windows には Linux `/proc/<pid>/smaps_rollup` の PSS に直接相当する単一カウンタがないため、Windows 標準の **Private Bytes（`PrivateUsage`、プロセス専有メモリ）** と **Working Set（`WorkingSetSize`、物理常駐メモリ）** の両方を全プロセス合計で記録する。
- **クリーン終了方式（`WM_CLOSE`）**:
  - `crates/desktop/src/main.rs` ではウィンドウ閉鎖イベントから `RunEvent::Exit` → `session.stop()` → 終了コード 0 へ遷移する。
  - Windows の `user32.EnumWindows` + `GetWindowThreadProcessId` で `root_pid` 所有のトップレベルウィンドウを特定し、`PostMessageW(hwnd, WM_CLOSE, 0, 0)` を送信することで実利用者のウィンドウ閉鎖と同一のクリーン終了を実行する。
  - 終了後 10 秒以内に観測済み全 `(pid, creation_time)` の生存が 0 件かつ HTTP 待受け閉鎖（`connect_ex != 0`）であることを検証する（WebView2 ブラウザプロセスは親終了後に数秒かけて全子プロセスを後始末するため、十分な待機枠を設ける）。
