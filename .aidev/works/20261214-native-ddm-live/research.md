# Research: 20261214-native-ddm-live

- `ts5250_hostserver::client::DdmClient` は `connect_ddm`, `open_member`, `DdmMember::write_one`, `DdmMember::write_many`, `DdmMember::close`, `DdmClient::close` を実装・単体検証済み。
- IBM i では DDM サービスは別ジョブ（`QRWTSRVR`）で動作するため `QTEMP` を共有しない。利用者許可のもと、認証ユーザー自身のライブラリー（PUB400 規約の `<USER>1`、無ければ `<USER>`）に一時 PF `TS5250DM`（`RCDLEN(20)`）を `CommandClient` で作成・削除する。
- `crates/hostserver/examples/hostserver_ifs_live_probe.rs` および `scripts/hostserver-ifs-live.py` の厳格契約パターンを踏襲する。
