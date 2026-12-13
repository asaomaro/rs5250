# Research: 20261213-native-dtaq-live

- `ts5250_hostserver::client::DataQueueClient` は既に `open`, `create`, `attributes`, `send`, `peek`, `receive`, `clear_all`, `clear_key`, `delete`, `close` をすべて実装・固定対向検証済み。
- `DataQueueCreateOptions::new(64, DataQueueOrder::Fifo)`、`DataQueueSelector::Unkeyed`、`DataQueueWait::IMMEDIATE` / `DataQueueWait::seconds(1)` が公開 API として利用可能。
- `QTEMP` は認証済み `Service::DataQueue` サーバーのジョブ固有ライブラリーであり、削除ステップで明示削除するうえにジョブ終了時にも自動消滅するため、PUB400 上の共有資源へ一切影響しない。
- 既存の `hostserver_verification.py` と `hostserver_program/process.py` を再利用することで、明示 `--env-file` / `--env-prefix PUB400` による秘密非閲覧・非漏洩とプロセス管理規約をそのまま継承できる。
