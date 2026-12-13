# Test Result: 20261213-native-sql-live

- **対象 HEAD**: `6f5af68`（既存コード変更なし）
- **対象環境**: PUB400（`.env.verify`: `VERIFY_TARGET=PUB400`, `VERIFY_TLS=false`、許可済み平文条件、TLS は固定対向で既検証）
- **Linux x86_64 実測結果** (`scripts/hostserver-database-live.py --security plaintext --env-prefix PUB400 --repeat 2`):
  - `read_only`: `{"ok":true,"requested_runs":2,"completed_runs":2,"platform":"linux","sql_operations":3,"exit_code":0,"child_stopped":true}`
  - `lob`: `{"ok":true,"requested_runs":2,"completed_runs":2,"platform":"linux","sql_operations":3,"exit_code":0,"child_stopped":true}`
  - `cancel`: `{"ok":true,"requested_runs":2,"completed_runs":2,"platform":"linux","sql_operations":2,"baseline_completed":true,"request_acknowledged":true,"request_delivery":"reply_received","control_closed":true,"target":"completed","exit_code":0,"child_stopped":true}`
- **Windows 11 x86_64 実測結果** (`C:\Windows\py.exe -3 -I scripts\hostserver-database-live.py --security plaintext --env-prefix PUB400 --repeat 2`):
  - `read_only`: `{"ok":true,"requested_runs":2,"completed_runs":2,"platform":"windows","sql_operations":3,"exit_code":0,"child_stopped":true}`
  - `lob`: `{"ok":true,"requested_runs":2,"completed_runs":2,"platform":"windows","sql_operations":3,"exit_code":0,"child_stopped":true}`
  - `cancel`: `{"ok":true,"requested_runs":2,"completed_runs":2,"platform":"windows","sql_operations":2,"baseline_completed":true,"request_acknowledged":true,"request_delivery":"reply_received","control_closed":true,"target":"completed","exit_code":0,"child_stopped":true}`
- **秘密・識別子確認**: 出力・証跡ともに秘密値、ホスト名、ユーザー名、SQL 本文、結果値を一切含まない。
- **AC4（進捗台帳整合）**: `python3 scripts/migration-progress.py --write && --check` → `OK 90.5% / full 57.1%`、`python3 -I scripts/tests/test_migration_progress.py` → 12/12 OK。
