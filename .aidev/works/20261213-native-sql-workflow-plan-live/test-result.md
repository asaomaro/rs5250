# Test Result: 20261213-native-sql-workflow-plan-live

- **対象環境**: PUB400（`.env.verify`: `VERIFY_TARGET=PUB400`, `VERIFY_TLS=false`、許可済み平文条件、TLS は固定対向で既検証）
- **単体・合成契約試験**:
  - `cargo test -p ts5250-hostserver --features client --all-targets --offline --locked`: 全件 PASS
  - `cargo test -p ts5250-hostserver --features client --lib sql_class_1 --offline --locked`: 2/2 PASS
  - `DISPLAY=:98 aidev smoke`: 19/19 PASS（合成 SQL probe 22 件含む）
- **Linux x86_64 実機 PUB400 実測** (`scripts/hostserver-database-live.py --security plaintext --env-prefix PUB400 --repeat 2`):
  - `workflow`: `{"ok":true,"requested_runs":2,"completed_runs":2,"platform":"linux","sql_operations":4,"parsed_rows":2,"committed_rows":2,"batch_completed":2,"statement_closed":true,"table_dropped":true,"uncertain_from":null,"uncertain_to":null,"exit_code":0}`
  - `plan`: `{"ok":true,"requested_runs":2,"completed_runs":2,"platform":"linux","sql_operations":1,"availability":"unavailable","exit_code":0}`（PUB400 一般権限の `-443/38501` 権限不足分類および閉鎖を確認。特権有りの採取・構築は合成対向で既検証）
- **Windows 11 x86_64 実機 PUB400 実測** (`C:\Windows\py.exe -3 -I scripts\hostserver-database-live.py --security plaintext --env-prefix PUB400 --repeat 2`):
  - `workflow`: `{"ok":true,"requested_runs":2,"completed_runs":2,"platform":"windows","sql_operations":4,"parsed_rows":2,"committed_rows":2,"batch_completed":2,"statement_closed":true,"table_dropped":true,"uncertain_from":null,"uncertain_to":null,"exit_code":0}`
  - `plan`: `{"ok":true,"requested_runs":2,"completed_runs":2,"platform":"windows","sql_operations":1,"availability":"unavailable","exit_code":0}`
- **秘密・識別子確認**: 出力・証跡ともに秘密値、ホスト名、ユーザー名、SQL 本文、結果値を一切含まない。
