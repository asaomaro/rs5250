# Test Result: 20261213-native-dtaq-live

## 1. 受入基準（AC1〜AC4）照合
- **AC1 (`--self-check`・ジョブ固有 `QTEMP` 10 工程・固定メタデータ)**: PASS
  - Linux (`PATH=/no-node-runtime ./target/debug/examples/hostserver_dtaq_live_probe --self-check`) / Windows (`PATH=C:\Windows\System32;C:\Windows`, `hostserver_dtaq_live_probe.exe --self-check`) 双方で exit 0 (`{"network":false,"ok":true,"scenario":"data_queue_lifecycle","steps":10,"version":1}`)
  - `QTEMP/TS5250DQ` のみを使用し、共有ライブラリに非接触。作成→属性→送信→参照→受信→1 秒待機空応答→削除→不在確認(`0xf001`/`QueueNotFound`)→接続閉鎖の 10 工程を固定メタデータのみで報告。
  - `scripts/hostserver-dtaq-live.py` の `decode()` が `common.decode_document`、整数型 `version==1`、ステップ別閉じた失敗分類 `STEP_FAILURES`、および `ok=false` 時の `len(steps) < len(STEPS)`・`fail["step"] == STEPS[len(steps)]` を厳格に検査することを確認。
- **AC2 (Linux x86_64 実機 PUB400 連続 2/2 合格)**: PASS
  - コマンド: `uv run --no-project --offline --env-file .env.pub400-verification.local /usr/bin/python3 -I scripts/hostserver-dtaq-live.py --binary target/debug/examples/hostserver_dtaq_live_probe --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`
  - 結果: `platform: "linux"`, `requested_runs: 2`, `completed_runs: 2`, `ok: true`, 全 10 ステップ確認, `exit_code: 0`, `child_stopped: true`, `failure: null`
- **AC3 (Windows 11 x86_64 実機 PUB400 連続 2/2 合格)**: PASS
  - コマンド: `C:\Windows\py.exe -3 -I scripts\hostserver-dtaq-live.py --binary %TEMP%\rs5250-win-target\debug\examples\hostserver_dtaq_live_probe.exe --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`
  - 結果: `platform: "windows"`, `requested_runs: 2`, `completed_runs: 2`, `ok: true`, 全 10 ステップ確認, `exit_code: 0`, `child_stopped: true`, `failure: null`
- **AC4 (秘密非出力・smoke・migration-progress)**: PASS
  - 秘密・接続先・ユーザー名・エントリ本文の非出力を確認。
  - `cargo test -p ts5250-hostserver --features client --all-targets --offline --locked`: exit 0
  - `DISPLAY=:98 aidev smoke`: pass (exit 0, 19 本)
  - `python3 scripts/migration-progress.py --check` / `python3 -I scripts/tests/test_migration_progress.py`: PASS（レビュー承認後に `T11.dtaq-live-linux` / `T11.dtaq-live-windows` を `accepted` へ更新し再検証）

## 2. 未確認範囲
- TLS 経路および keyed Data Queue への実機接続は本 work の対象外（`T11.dtaq-live-*` の受入条件である実機送受信・待機・作成・削除のジョブ固有ライフサイクルに限定）。
