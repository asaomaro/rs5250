# Task Results: 20261213-native-sql-live

## T1（Linux・Windows 実機 PUB400 SQL `read_only` / `lob` / `cancel` 2 ラウンド検証）
- **対象 HEAD**: `6f5af68`（製品コード変更なし）
- **Linux x86_64** (`target/debug/examples/hostserver_database_probe`):
  - `read_only`: `completed_runs: 2/2`, `ok: true`, `sql_operations: 3`, `exit_code: 0`
  - `lob`: `completed_runs: 2/2`, `ok: true`, `sql_operations: 3`, `exit_code: 0`
  - `cancel`: `completed_runs: 2/2`, `ok: true`, `sql_operations: 2`, `baseline_completed: true`, `request_acknowledged: true`, `control_closed: true`, `target: completed`, `exit_code: 0`
- **Windows 11 x86_64** (`%TEMP%\rs5250-win-target\debug\examples\hostserver_database_probe.exe`):
  - `read_only`: `completed_runs: 2/2`, `ok: true`, `sql_operations: 3`, `exit_code: 0`
  - `lob`: `completed_runs: 2/2`, `ok: true`, `sql_operations: 3`, `exit_code: 0`
  - `cancel`: `completed_runs: 2/2`, `ok: true`, `sql_operations: 2`, `baseline_completed: true`, `request_acknowledged: true`, `control_closed: true`, `target: completed`, `exit_code: 0`
- **進捗経路への影響**: 独立最終レビュー通過後に `T11.sql-live-linux`（1/40）と `T11.sql-live-windows`（1/40）を `accepted` へ更新予定（`90.1% → 90.5%`）。
