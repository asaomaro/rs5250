# Test Result: 20261213-native-program-business-live

## 1. 受入基準（AC1〜AC4）照合
- **AC1 (`--self-check` および 34 件契約試験)**: PASS
  - Linux (`PATH=/no-node-runtime`) / Windows (`PATH=C:\Windows\System32;C:\Windows`) 双方で `hostserver_program_probe --self-check` exit 0 (`{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}`)
  - Linux (`/usr/bin/python3 -I`) / Windows (`C:\Windows\py.exe -3 -I`) 双方で `scripts/tests/test_hostserver_program_live.py` 34/34 OK
- **AC2 (Linux x86_64 実機 PUB400 `--scenario queue` 連続 2/2 合格)**: PASS
  - コマンド: `uv run --no-project --offline --env-file .env.pub400-verification.local /usr/bin/python3 -I scripts/hostserver-program-live.py --binary target/debug/examples/hostserver_program_probe --scenario queue --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`
  - 結果: `platform: "linux"`, `requested_runs: 2`, `completed_runs: 2`, `ok: true`, 全 32 工程 (`job_before`, `absence_before_create`, `create`, `post_create_job`, 3 サイクル×8 工程, `wait_empty`, `pre_cleanup_job`, `delete`, `absence_after_delete`), `ownership: {creation: "confirmed", job: "matched", remote_unknown: false}`, `cleanup: {absence_confirmed: true, attempted: true, deleted: true, job_checked: true, ok: true, reason: "completed"}`, `close: {attempted: true, failure: null, ok: true}`, `exit_code: 0`, `child_stopped: true`
- **AC3 (Windows 11 x86_64 実機 PUB400 `--scenario queue` 連続 2/2 合格)**: PASS
  - コマンド: `C:\Windows\py.exe -3 -I scripts\hostserver-program-live.py --binary %TEMP%\rs5250-win-target\debug\examples\hostserver_program_probe.exe --scenario queue --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`
  - 結果: `platform: "windows"`, `requested_runs: 2`, `completed_runs: 2`, `ok: true`, 全 32 工程, `ownership: {creation: "confirmed", job: "matched", remote_unknown: false}`, `cleanup.reason: "completed"`, `close.ok: true`, `exit_code: 0`, `child_stopped: true`
- **AC4 (秘密非出力・smoke・migration-progress)**: PASS
  - 秘密・接続先・ユーザー名・メッセージ本文の非出力を確認（ジョブ固有 `QTEMP/VERIFYQ` 完結・削除後不在確認済み）。
  - `DISPLAY=:98 aidev smoke`: pass (exit 0, 19 本)
  - `python3 scripts/migration-progress.py --check` / `python3 -I scripts/tests/test_migration_progress.py`: レビュー承認後に `T11.program-business-linux` / `T11.program-business-windows` を `accepted` へ更新し検証。

## 2. 未確認範囲
- TLS 経路（固定対向で既検証）および共有ライブラリー上のオブジェクト操作は対象外。
