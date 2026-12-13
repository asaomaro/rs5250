# Decisions: 20261213-native-sql-live

## D1: 既存検証ハーネスで PUB400 平文 `read_only`/`lob`/`cancel` を Linux・Windows 各 2 ラウンド検証する
- **判断**: `T11.sql-live-linux` / `T11.sql-live-windows` の受入対象である「SQL準備・実行・行/LOB取得・取消」を、既存の `scripts/hostserver-database-live.py` + 両 OS コンパイル済み `hostserver_database_probe` による実機 PUB400 検証で確定する。
- **理由**: `transaction` / `workflow` / `plan` は `T11.sql-workflow-live-*` / `T11.sql-plan-live-*` の別経路かつ `pub400` 固有の `QTEMP` / 権限応答調査が必要なため分離し、検証済みの基本 SQL + LOB + 取消を先に着地させる。
