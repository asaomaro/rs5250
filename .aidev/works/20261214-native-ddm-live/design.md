# Design: 20261214-native-ddm-live

## 1. `crates/hostserver/examples/hostserver_ddm_live_probe.rs`
- `crates/hostserver/Cargo.toml` に `required-features = ["client"]` で登録する。
- `--self-check`: ネットワーク無しで `DdmOptions`・`DdmRecordLayout`（20 バイト `CHAR(20)`）・`DdmRecord` の準備検査を行い `{"version":1,"scenario":"ddm_lifecycle","ok":true,"network":false,"steps":12}` を返す（AC1）。
- 通常モード: `support::read_input` → `admit` → `drop(input)` → `reserve_output(1024)` を行い、以下 12 工程を実行する（AC1, AC4）:
  1. `command_open`（`Service::Command` + `CommandClient::open`）
  2. `own_library`（`QSYS/CHKOBJ OBJ(<USER>1) OBJTYPE(*LIB)`、不在なら `<USER>` を選択。ライブラリー名は一切出力しない）
  3. `pf_created`（`QSYS/CRTPF FILE(<LIB>/TS5250DM) RCDLEN(20)`）
  4. `ddm_authenticated`（`Client::connect_ddm`）
  5. `member_opened`（`DdmClient::open_member`、`record_bytes == 20` 確認）
  6. `write_one`（1 行書込み、`confirmed_rows == 1`, `failure == None`）
  7. `write_many`（2 行一括書込み、`confirmed_rows == 2`, `failure == None`）
  8. `member_closed`（`DdmMember::close()`）
  9. `ddm_closed`（`DdmClient::close()`）
  10. `pf_deleted`（`QSYS/DLTF FILE(<LIB>/TS5250DM)`）
  11. `pf_absent`（`QSYS/CHKOBJ OBJ(<LIB>/TS5250DM) OBJTYPE(*FILE)` の不在確認）
  12. `command_closed`（`CommandClient::close()`）

## 2. `scripts/hostserver-ddm-live.py`
- `hostserver_verification.py`・`common.decode_document`・ステップ別閉じた `STEP_FAILURES` を用い、Linux / Windows 双方で連続 2 ラウンド検証と厳格契約検査を行う（AC2, AC3, AC4）。
