# Research: 20261214-native-ifs-live

- `ts5250_hostserver::client::IfsClient` は `open`, `stat`, `list_directory`, `create_directory`, `write_text_file`, `read_text_file`, `rename`, `delete_file`, `remove_directory`, `close` をすべて実装・単体検証済み。
- `crates/hostserver/examples/hostserver_dtaq_live_probe.rs` および `scripts/hostserver-dtaq-live.py` のパターン（`support::read_input` + `drop(input)` + `reserve_output` + `common.decode_document` + ステップ別 `STEP_FAILURES`）をそのまま踏襲できる。
- 利用者から 2026-12-14 に PUB400 上の本人ホーム領域の自由利用が明示承認された。
