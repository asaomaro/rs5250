# Design: 20261214-native-spool-live

## 1. `crates/hostserver/examples/hostserver_spool_live_probe.rs`
- `crates/hostserver/Cargo.toml` に `required-features = ["client"]` で登録する。
- `--self-check`: ネットワーク無しで準備検査を行い `{"version":1,"scenario":"spool_lifecycle","ok":true,"network":false,"steps":13}` を返す（AC1）。
- 通常モード: `support::read_input` → `admit` → `drop(input)` → `reserve_output(1024)` を行い、以下 13 工程を実行する（AC1, AC4）:
  1. `command_open`
  2. `spool_created`（`OVRPRTF FILE(QPRTLIBL) USRDTA('RS5250SP') OVRSCOPE(*JOB)` + `DSPLIBL OUTPUT(*PRINT)`）
  3. `spool_listed`（`SpoolQuery` で `RS5250SP` かつ `job_user == profile` の `QPRTLIBL` を特定）
  4. `command_closed`
  5. `print_open`
  6. `scs_attributes`（`format == "*SCS"`, `job_ccsid`, `available_bytes` 確認）
  7. `waiting_message_checked`（`retrieve_waiting_message == Ok(None)`）
  8. `eof`（`read_spooled_file` が `Eof`・非空本文）
  9. `spool_closed`（`SpoolCleanup::Acknowledged`）
  10. `scs_decoded`（`decode_scs` が `!truncated_tail && !pages.is_empty()`）
  11. `spool_deleted`（`delete_spooled_file` が `SpoolMutationOutcome::Acknowledged`）
  12. `spool_absent`（削除後 `retrieve_spool_attributes` が `HostRefused` で不在確認）
  13. `print_closed`（`PrintClient::close()`）

## 2. `scripts/hostserver-spool-live.py`
- `hostserver_verification.py`・`common.decode_document`・ステップ別閉じた `STEP_FAILURES` を用い、Linux / Windows 双方で連続 2 ラウンド検証と厳格契約検査を行う（AC2, AC3, AC4）。
