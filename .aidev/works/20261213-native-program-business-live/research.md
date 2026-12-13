# Research: 20261213-native-program-business-live

- `crates/hostserver/examples/hostserver_program_probe/queue.rs` は既にジョブ固有 `QTEMP/VERIFYQ` のみを使う型付き CL（`CHKOBJ`/`CRTMSGQ`/`DLTMSGQ`）および `QMHSNDM`/`QMHRCVM` の完全な業務操作＋後片付けシナリオ（`--scenario queue`）を実装済み。
- `scripts/hostserver-program-live.py` と `scripts/hostserver_program/contract.py` も `queue` シナリオの厳格な閉じた JSON 契約（`QUEUE_MAIN` 29 工程 + `CLEANUP_STEPS` 3 工程）を検証済み。
- 共有ライブラリーへ一切触れず `QTEMP` 内で完結するため、PUB400 実機上で安全に連続 2 ラウンド実行できる。
