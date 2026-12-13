# Task Results: 20261213-native-program-business-live

## T1 完了記録
- 対象 HEAD 基盤: `8b2660a`（branch `feature/native-program-business-live`）
- 製品・プローブコード変更: なし（既存 `crates/hostserver/examples/hostserver_program_probe/queue.rs` および `scripts/hostserver-program-live.py` が無修正で実機 PUB400 両 OS 連続 2/2 合格）
- 検証結果:
  - Linux x86_64:
    - `cargo build -p ts5250-hostserver --features client --example hostserver_program_probe --offline --locked`: exit 0
    - `PATH=/no-node-runtime ./target/debug/examples/hostserver_program_probe --self-check`: `{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}` (exit 0)
    - `PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py`: 34/34 OK
    - 実機 PUB400 (`--scenario queue --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`): `completed_runs: 2, ok: true`, 全 32 工程（`job_before`, `absence_before_create`, `create`, `post_create_job`, 3 サイクル×8 工程, `wait_empty`, `pre_cleanup_job`, `delete`, `absence_after_delete`）, `cleanup: {absence_confirmed: true, attempted: true, deleted: true, job_checked: true, ok: true, reason: "completed"}`, `close: {attempted: true, ok: true}` (exit 0)
  - Windows 11 x86_64:
    - `cargo build -p ts5250-hostserver --features client --example hostserver_program_probe --offline --locked` (`%TEMP%\rs5250-win-target`): exit 0
    - `PATH=C:\Windows\System32;C:\Windows` での `--self-check`: exit 0
    - `C:\Windows\py.exe -3 -I scripts\tests\test_hostserver_program_live.py`: 34/34 OK
    - 実機 PUB400 (`C:\Windows\py.exe -3 -I scripts\hostserver-program-live.py --scenario queue --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`): `completed_runs: 2, ok: true`, 全 32 工程, `cleanup.reason: "completed"`, `close.ok: true` (exit 0)
  - `DISPLAY=:98 aidev smoke`: pass (exit 0, 19 本)
- 受入経路影響: `T11.program-business-linux`, `T11.program-business-windows`（独立最終レビュー通過後に `accepted` へ更新）
