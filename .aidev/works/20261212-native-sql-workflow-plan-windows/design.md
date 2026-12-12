# Design — `20261212-native-sql-workflow-plan-windows`

## 1. Windows x86_64 MSVC ビルドと全ターゲット試験 (AC1)
- リポジトリルート（`\\wsl.localhost\Ubuntu\workspaces\ts5250-rust`）から native Windows の `C:\Users\makku\.cargo\bin\cargo.exe` を用い、Windows NTFS 専用 `--target-dir C:\Users\makku\AppData\Local\Temp\rs5250-win-target` へ以下を実行する:
  1. `cargo.exe build -j 4 -p ts5250-hostserver --features client --examples --offline --locked --target-dir C:\Users\makku\AppData\Local\Temp\rs5250-win-target`
  2. `cargo.exe test -j 4 -p ts5250-hostserver --features client --all-targets --offline --locked --target-dir C:\Users\makku\AppData\Local\Temp\rs5250-win-target`
- Windows 固有のコンパイルエラー・警告やテスト失敗があれば、Linux 回帰を起こさない最小修正を適用して両 OS で再検証する。

## 2. native Windows 固定対向結合検証 (AC2)
- WSL Python の kill relay を一切使わず、native Windows PowerShell / native Windows Python（`py -3 -I`）から Windows 版 `hostserver_database_probe.exe` を実行する:
  1. Node なし PATH（`$env:PATH = "C:\Windows\System32;C:\Windows"`）で `C:\Users\makku\AppData\Local\Temp\rs5250-win-target\debug\examples\hostserver_database_probe.exe --self-check` を実行し、`ok: true`, `network: false`, 6 シナリオ（`read_only`, `lob`, `transaction`, `cancel`, `workflow`, `plan`）を確認する。
  2. Node なし PATH で `py -3 -I scripts\tests\test_hostserver_database_live.py`（12 tests OK）を実行する。
  3. Node なし PATH で `py -3 -I scripts\tests\test_hostserver_database_probe.py C:\Users\makku\AppData\Local\Temp\rs5250-win-target\debug\examples\hostserver_database_probe.exe`（22 cases passed: `workflow_cases: 3`, `plan_cases: 4`, `nodefree_child: true`）を実行する。

## 3. 証跡記録・独立最終レビュー・台帳更新 (AC3)
- 実行コマンド・対象 HEAD・Windows `hostserver_database_probe.exe` の SHA-256・終了結果を `task-results.md` および `test-result.md` に記録する（秘密・資格情報・実機本文は一切含めない）。
- 独立最終レビュー承認後に前回スナップショット `docs/migration/snapshots/before-20261212-sql-workflow-plan-windows.json` を保存し、`docs/migration/progress.json` の `T11.sql-workflow-api-windows` および `T11.sql-plan-api-windows` を受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる。

## 4. 要件（AC）との対応
- AC1 → 1 節（Windows MSVC examples ビルド + `--all-targets` 試験）
- AC2 → 2 節（Node なし native Windows `--self-check` + `test_hostserver_database_live.py` + `test_hostserver_database_probe.py`）
- AC3 → 3 節（証跡記録 + 独立最終レビュー + スナップショット保存 + `progress.json` 更新）
