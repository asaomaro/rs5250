# Decisions: 20261213-native-dtaq-live

## D1: 既存 `hostserver_program_probe --scenario data_queue`（不在確認専用）を壊さず、`QTEMP` ライフサイクル専用プローブを新設する
- **判断**: `crates/hostserver/examples/hostserver_dtaq_live_probe.rs` と `scripts/hostserver-dtaq-live.py` を新設し、ジョブ固有の `QTEMP/TS5250DQ` 上で作成・属性・送信・peek・受信・1 秒待機空応答・削除・削除後不在確認・閉鎖を一貫検証する。
- **理由**: 既存の `hostserver_program_probe` 契約試験（34 件）を変更せずに維持しつつ、`T11.dtaq-live-linux` / `T11.dtaq-live-windows` の全要求（送受信・待機・作成・削除・閉鎖）を PUB400 上で安全に実測できるため。
