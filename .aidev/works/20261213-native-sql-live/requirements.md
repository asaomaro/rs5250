# Requirements: 実機 IBM i (PUB400) SQL 準備・実行・行/LOB取得・取消検証（T11.sql-live-linux / T11.sql-live-windows）

## 目的
移行進捗 `T11.sql-live-linux` および `T11.sql-live-windows`（「SQL準備・実行・行/LOB取得・取消を実機で完了する」、Linux x86_64 / Windows x86_64）を、既存のコンパイル済み Rust ネイティブ SQL プローブ（`hostserver_database_probe` / `hostserver_database_probe.exe`）と `scripts/hostserver-database-live.py` を用いて許可済み平文条件の PUB400 実機で検証し受け入れる。

## スコープ
- 対象: Linux x86_64 (`target/debug/examples/hostserver_database_probe`) および Windows 11 x86_64 (`%TEMP%\rs5250-win-target\debug\examples\hostserver_database_probe.exe`) による実機 PUB400 平文検証（`read_only`, `lob`, `cancel` 各 2 ラウンド）。
- 資格情報は明示の `--env-file` / プロセス環境経由（`--env-prefix PUB400`）で渡し、秘密ファイルを読まず・出力せず・証跡へ実識別子や本文を記録しない。
- スコープ外: TLS（固定対向で既検証）、`transaction` / `workflow` / `plan`（別 work で調査・検証）、製品コード変更なし。

## 受け入れ基準（AC）
- [ ] AC1: Linux x86_64 で `scripts/hostserver-database-live.py` + `hostserver_database_probe` により `read_only`・`lob`・`cancel` が各 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`）すること。
- [ ] AC2: Windows 11 x86_64 で `C:\Windows\py.exe -3 -I scripts\hostserver-database-live.py` + `hostserver_database_probe.exe` により `read_only`・`lob`・`cancel` が各 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`）すること。
- [ ] AC3: 証跡に秘密・実ホスト識別子・SQL 本文・結果値を含めず、固定メタデータのみ記録すること。
- [ ] AC4: `docs/migration/progress.json` / `progress.md` の検証（`migration-progress.py --check`、`test_migration_progress.py`）が通ること。
