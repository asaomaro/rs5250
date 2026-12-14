# Test Result: 20261214-native-spool-live

## 1. 受入基準（AC1〜AC4）照合
- **AC1 (`--self-check`・本人ジョブ専用スプール 13 工程・固定メタデータ)**: PASS
  - Linux (`PATH=/no-node-runtime`) / Windows (`PATH=C:\Windows\System32;C:\Windows`) 双方で `--self-check` exit 0 (`{"network":false,"ok":true,"scenario":"spool_lifecycle","steps":13,"version":1}`)
  - `OVRPRTF USRDTA('RS5250SP')` + `DSPLIBL OUTPUT(*PRINT)` で毎回新規生成した本人所有 `QPRTLIBL` スプールのみを対象に、一覧特定・属性取得・待ちメッセージ確認・本文取得・ハンドル閉鎖・SCS 復号・削除・削除後不在確認・接続閉鎖の全 13 工程を固定メタデータのみで報告。
- **AC2 (Linux x86_64 実機 PUB400 連続 2/2 合格)**: PASS
  - コマンド: `uv run --no-project --offline --env-file .env.pub400-verification.local /usr/bin/python3 -I scripts/hostserver-spool-live.py --binary target/debug/examples/hostserver_spool_live_probe --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`
  - 結果: `platform: "linux"`, `requested_runs: 2`, `completed_runs: 2`, `ok: true`, 13/13 steps, `exit_code: 0`, `child_stopped: true`, `failure: null`
- **AC3 (Windows 11 x86_64 実機 PUB400 連続 2/2 合格)**: PASS
  - コマンド: `C:\Windows\py.exe -3 -I scripts\hostserver-spool-live.py --binary %TEMP%\rs5250-win-target\debug\examples\hostserver_spool_live_probe.exe --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`
  - 結果: `platform: "windows"`, `requested_runs: 2`, `completed_runs: 2`, `ok: true`, 13/13 steps, `exit_code: 0`, `child_stopped: true`, `failure: null`
- **AC4 (秘密非出力・厳格デコード・smoke・migration-progress)**: PASS
  - 厳格デコード負対照 5 件すべて `InvalidReceipt` 拒否 (`SPOOL_DECODE_OK 5`)。
  - `DISPLAY=:98 aidev smoke`: pass (exit 0, 19 本)
  - 秘密・接続先・ユーザー名・ジョブ番号・スプール本文の非出力を確認。`migration-progress.py --check` / `test_migration_progress.py` は独立最終レビュー承認後に更新・検証。

## 2. 未確認範囲
- 実機 PUB400 には対話型印刷ライター上の `MSGW` 状態スプールが存在しないため、`SpoolWaitingMessage::answer` による返信応答は固定対向単体試験（`client::print::tests::message`）で検証済みとし、実機では `retrieve_waiting_message == Ok(None)` と本文取得・SCS 復号・削除・削除後不在確認を検証した。TLS 経路は固定対向で既検証。
