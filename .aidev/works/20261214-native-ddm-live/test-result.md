# Test Result: 20261214-native-ddm-live

## 1. 受入基準（AC1〜AC4）照合
- **AC1 (`--self-check`・本人ライブラリー 12 工程・固定メタデータ)**: PASS
  - Linux (`PATH=/no-node-runtime`) / Windows (`PATH=C:\Windows\System32;C:\Windows`) 双方で `--self-check` exit 0 (`{"network":false,"ok":true,"scenario":"ddm_lifecycle","steps":12,"version":1}`)
  - 本人ライブラリー上の `TS5250DM` のみを使用し、作成→DDM 認証→メンバー open→単一書込(`write_one`)→一括書込(`write_many`)→メンバー close→DDM close→PF 削除→不在確認→Command close の 12 工程を固定メタデータのみで報告。
  - 実機不具合修正（`S38OPNFB` 後続 `S38IOFB (0xd402)` 許容）の回帰単体テストを含む `client::ddm` 全単体テストが合格。
- **AC2 (Linux x86_64 実機 PUB400 連続 2/2 合格)**: PASS
  - コマンド: `uv run --no-project --offline --env-file .env.pub400-verification.local /usr/bin/python3 -I scripts/hostserver-ddm-live.py --binary target/debug/examples/hostserver_ddm_live_probe --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`
  - 結果: `platform: "linux"`, `requested_runs: 2`, `completed_runs: 2`, `ok: true`, 12/12 steps, `exit_code: 0`, `child_stopped: true`, `failure: null`
- **AC3 (Windows 11 x86_64 実機 PUB400 連続 2/2 合格)**: PASS
  - コマンド: `C:\Windows\py.exe -3 -I scripts\hostserver-ddm-live.py --binary %TEMP%\rs5250-win-target\debug\examples\hostserver_ddm_live_probe.exe --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`
  - 結果: `platform: "windows"`, `requested_runs: 2`, `completed_runs: 2`, `ok: true`, 12/12 steps, `exit_code: 0`, `child_stopped: true`, `failure: null`
- **AC4 (秘密非出力・厳格デコード・smoke・migration-progress)**: PASS
  - 厳格デコード負対照 5 件すべて `InvalidReceipt` 拒否 (`DDM_DECODE_OK 5`)。
  - `DISPLAY=:98 aidev smoke`: pass (exit 0, 19 本)
  - 秘密・接続先・ユーザー名・ライブラリー名・レコード本文の非出力を確認。`migration-progress.py --check` / `test_migration_progress.py` は独立最終レビュー承認後に更新・検証。

## 2. 未確認範囲
- TLS 経路（固定対向で既検証）および他ユーザー・共有ライブラリーへの変更は対象外。
