# Requirements: 実機 IBM i (PUB400) 型付き CL 業務操作検証（T11.program-business-linux / T11.program-business-windows）

## 目的
移行進捗 `T11.program-business-linux` および `T11.program-business-windows`（「型付きCLの業務操作を実機で完了する」、Linux x86_64 / Windows x86_64）を、既存の `hostserver_program_probe`（`--scenario queue`）と `scripts/hostserver-program-live.py` を用いて、ジョブ固有の `QTEMP/VERIFYQ` 上で実機 PUB400（許可済み平文条件）にて検証し受け入れる。

## スコープ
- 対象: 既存 `crates/hostserver/examples/hostserver_program_probe/queue.rs` と `scripts/hostserver-program-live.py` による `--scenario queue` の実機 PUB400 連続 2 ラウンド検証（Linux x86_64 / Windows 11 x86_64）。
- 検証内容: ジョブ固有 `QTEMP/VERIFYQ` に対する `QSYS/CHKOBJ`（作成前不在確認）・`QSYS/CRTMSGQ`（型付き CL 作成）・`QMHSNDM` / `QMHRCVM` 3 サイクル（長さ 3/10/40 の送信・参照・再参照・旧キー・空確認・削除・削除後空確認）・`wait_empty`・`QSYS/DLTMSGQ`（後片付け）・`absence_after_delete`（削除後不在確認）および接続閉鎖。
- スコープ外: 共有ライブラリー上のオブジェクト作成・削除、TLS（固定対向で既検証）。

## 受け入れ基準（AC）
- [x] AC1: 既存 `hostserver_program_probe --self-check`（Node 非依存 PATH、通信なし）と `scripts/tests/test_hostserver_program_live.py`（34 件）が通ること。
- [x] AC2: Linux x86_64 で `scripts/hostserver-program-live.py --scenario queue --security plaintext --env-prefix PUB400 --repeat 2` が連続 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`, `cleanup_reason: "completed"`）すること。
- [x] AC3: Windows 11 x86_64 で `C:\Windows\py.exe -3 -I scripts\hostserver-program-live.py --scenario queue --security plaintext --env-prefix PUB400 --repeat 2` が連続 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`, `cleanup_reason: "completed"`）すること。
- [x] AC4: 秘密・実ホスト識別子・本文を出力・記録せず、`DISPLAY=:98 aidev smoke`（19 本）および `migration-progress.py --check` / `test_migration_progress.py` が通ること。
