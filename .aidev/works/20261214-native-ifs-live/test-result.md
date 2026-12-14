# Test Result: 20261214-native-ifs-live

## 1. 受入基準（AC1〜AC4）照合
- **AC1 (`--self-check`・本人ホーム配下 12 工程・固定メタデータ)**: PASS
  - Linux (`PATH=/no-node-runtime`) / Windows (`PATH=C:\Windows\System32;C:\Windows`) 双方で `--self-check` exit 0 (`{"network":false,"ok":true,"scenario":"ifs_lifecycle","steps":12,"version":1}`)
  - `/home/<profile>/ts5250_ifs_live` のみに限定して作成→書込→一覧→読取→上書更新→改名→改名後読取＋旧名不在確認→ファイル削除→ディレクトリ削除＋不在確認→閉鎖の全 12 工程を固定メタデータのみで報告。
- **AC2 (Linux x86_64 実機 PUB400 連続 2/2 合格)**: PASS
  - コマンド: `uv run --no-project --offline --env-file .env.pub400-verification.local /usr/bin/python3 -I scripts/hostserver-ifs-live.py --binary target/debug/examples/hostserver_ifs_live_probe --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`
  - 結果: `platform: "linux"`, `requested_runs: 2`, `completed_runs: 2`, `ok: true`, 12/12 steps, `exit_code: 0`, `child_stopped: true`, `failure: null`
- **AC3 (Windows 11 x86_64 実機 PUB400 連続 2/2 合格)**: PASS
  - コマンド: `C:\Windows\py.exe -3 -I scripts\hostserver-ifs-live.py --binary %TEMP%\rs5250-win-target\debug\examples\hostserver_ifs_live_probe.exe --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`
  - 結果: `platform: "windows"`, `requested_runs: 2`, `completed_runs: 2`, `ok: true`, 12/12 steps, `exit_code: 0`, `child_stopped: true`, `failure: null`
- **AC4 (秘密非出力・厳格デコード・smoke・migration-progress)**: PASS
  - 厳格デコード負対照 5 件（`version: true`、重複キー、任意文字列 `fail["kind"]`、ステップ不一致、12/12 完了かつ `ok: false`）すべて `InvalidReceipt` 拒否 (`IFS_DECODE_OK 5`)。
  - `DISPLAY=:98 aidev smoke`: pass (exit 0, 19 本)
  - 秘密・接続先・ユーザー名・ファイル本文の非出力を確認。`migration-progress.py --check` / `test_migration_progress.py` は独立最終レビュー承認後に更新・検証。

## 2. 未確認範囲
- TLS 経路（固定対向で既検証）および他ユーザー・システム領域への変更は対象外。
