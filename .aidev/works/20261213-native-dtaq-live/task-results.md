# Task Results: 20261213-native-dtaq-live

## T1 完了記録
- 対象 HEAD 基盤: `f82a981`（branch `feature/native-dtaq-live`）
- 追加資産:
  - `crates/hostserver/Cargo.toml`: `[[example]] name = "hostserver_dtaq_live_probe"` (`required-features = ["client"]`)
  - `crates/hostserver/examples/hostserver_dtaq_live_probe.rs`: `QTEMP/TS5250DQ` の閉じたライフサイクル（`data_queue_open` → `created` → `attributes` → `sent` → `peeked` → `received` → `waited_empty` 1秒 → `deleted` → `absent_after_delete` → `closed`）を検証する native probe。秘密・接続先・利用者・エントリ本文を出力しない閉じた JSON 契約。
  - `scripts/hostserver-dtaq-live.py`: `hostserver_verification` 共通基盤を用いる stdlib 単独ハーネス。
- 検証結果:
  - Linux x86_64:
    - `cargo build -p ts5250-hostserver --features client --example hostserver_dtaq_live_probe --offline --locked`: exit 0（警告 0）
    - `PATH=/no-node-runtime ./target/debug/examples/hostserver_dtaq_live_probe --self-check`: `{"network":false,"ok":true,"scenario":"data_queue_lifecycle","steps":10,"version":1}` (exit 0)
    - 実機 PUB400 (`--security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`): `completed_runs: 2, ok: true`（2/2 連続で全 10 ステップ確認、exit 0）
  - Windows 11 x86_64:
    - `cargo build -p ts5250-hostserver --features client --example hostserver_dtaq_live_probe --offline --locked` (`%TEMP%\rs5250-win-target`): exit 0
    - `PATH=C:\Windows\System32;C:\Windows` での `--self-check`: `{"network":false,"ok":true,"scenario":"data_queue_lifecycle","steps":10,"version":1}` (exit 0)
    - 実機 PUB400 (`C:\Windows\py.exe -3 -I scripts\hostserver-dtaq-live.py --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000`): `completed_runs: 2, ok: true`（2/2 連続で全 10 ステップ確認、exit 0）
  - 回帰・全体確認:
    - `cargo test -p ts5250-hostserver --features client --all-targets --offline --locked`: exit 0（全試験合格）
    - `DISPLAY=:98 aidev smoke`: pass（exit 0, 19/19）
- 受入経路影響: `T11.dtaq-live-linux`, `T11.dtaq-live-windows`（独立最終レビュー通過後に `accepted` へ更新）
