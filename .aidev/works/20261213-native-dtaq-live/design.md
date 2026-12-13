# Design: 20261213-native-dtaq-live

## 1. `crates/hostserver/examples/hostserver_dtaq_live_probe.rs`
- `crates/hostserver/Cargo.toml` に `required-features = ["client"]` で登録する。
- `--self-check`: ネットワーク無しで固定 `QTEMP/TS5250DQ`・`DataQueueOptions`・`DataQueueCreateOptions` を準備検証し `{"version":1,"scenario":"data_queue_lifecycle","ok":true,"network":false,"steps":10}` を返す（AC1）。
- 通常モード: stdin から有界 JSON（`host`/`user`/`password`/`security`/`timeout_ms`/`bootstrap_timeout_ms`/`data_queue_ccsid` 等、既存 `support` と同型）を読み、接続前に検証・出力容量予約を行う。
- 実行工程（10 工程、固定名のみ出力し本文・識別子を出さない）:
  1. `data_queue_open`
  2. `created`（`QTEMP/TS5250DQ`, FIFO, max 64 bytes）
  3. `attributes`（`max_entry_bytes == 64`）
  4. `sent`（固定 6 バイト `b"RS5250"`）
  5. `peeked`（`Unkeyed`, `IMMEDIATE`, 受信本文が `b"RS5250"` と一致）
  6. `received`（`Unkeyed`, `seconds(1)`, 受信本文が `b"RS5250"` と一致）
  7. `waited_empty`（`Unkeyed`, `seconds(1)`, `DataQueueRead::Empty`）
  8. `deleted`（`QTEMP/TS5250DQ` 削除確認）
  9. `absent_after_delete`（`attributes` が `QueueNotFound (0xf001)`）
  10. `closed`（`DataQueueClient::close()`）

## 2. `scripts/hostserver-dtaq-live.py`
- 既存 `hostserver_verification.py` と `hostserver_program/process.py` を再利用し、`--binary`, `--security`, `--env-prefix`, `--repeat 2`, `--ccsid 37` を受け取り、固定契約（10 工程・閉じた失敗分類・秘密非混入）を検査する（AC2, AC3, AC4）。
