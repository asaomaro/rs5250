# Research: 20261213-native-sql-live

- `.env.verify` は `VERIFY_TARGET=PUB400`・`VERIFY_TLS=false` を指定しており、秘密は `.env.pub400-verification.local` に格納されている（内容非閲覧、`--env-file` + `--env-prefix PUB400` でプロセスへ注入）。
- `docs/reference/native-hostserver-database.md` の手順に従い、Linux は `target/debug/examples/hostserver_database_probe`、Windows 11 は `%TEMP%\rs5250-win-target\debug\examples\hostserver_database_probe.exe` を使用する。
- 固定シナリオの対応:
  - `read_only`: 準備済み整数 marker 再利用、NULL・負小数・文字、結果終端・解放（3 SQL ops）
  - `lob`: BLOB/CLOB 分割読取り、入力 locator 書込み・切詰め・bind・解放（3 SQL ops）
  - `cancel`: 別途認証した制御接続による取消要求・応答・元 SQL 結果・両接続閉鎖（2 SQL ops）
