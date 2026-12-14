# Research: 20261214-native-spool-live

- `ts5250_hostserver::client::PrintClient` は `open`, `retrieve_spool_attributes`, `retrieve_waiting_message`, `read_spooled_file`, `delete_spooled_file`, `close` を実装・単体検証済み。
- `QSYS/OVRPRTF FILE(QPRTLIBL) USRDTA('RS5250SP') OVRSCOPE(*JOB)` + `QSYS/DSPLIBL OUTPUT(*PRINT)` で本人ジョブ固有の軽量 SCS スプールを生成でき、`SpoolQuery { user_data: Some("RS5250SP"), .. }` で既存スプールと完全に分離して特定・削除できる。
- `crates/hostserver/examples/hostserver_ddm_live_probe.rs` および `scripts/hostserver-ddm-live.py` の厳格契約パターンを踏襲する。
