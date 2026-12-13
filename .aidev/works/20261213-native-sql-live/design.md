# Design: 20261213-native-sql-live

- 既存 `scripts/hostserver-database-live.py` と両 OS ビルド済み `hostserver_database_probe` バイナリをそのまま実行し、新規コードや互換層は追加しない。
- AC1: Linux 上で `uv run --no-project --offline --env-file .env.pub400-verification.local /usr/bin/python3 -I scripts/hostserver-database-live.py --binary target/debug/examples/hostserver_database_probe --scenario <read_only|lob|cancel> --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000` を直列実行する。
- AC2: Windows 11 上で同等の環境注入と `C:\Windows\py.exe -3 -I scripts\hostserver-database-live.py --binary %TEMP%\rs5250-win-target\debug\examples\hostserver_database_probe.exe --scenario <read_only|lob|cancel> --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000` を直列実行する。
- AC3/AC4: `hostserver-database-live.py` の閉じた JSON メタデータのみを `test-result.md` へ記録し、独立最終レビュー通過後に `T11.sql-live-linux` と `T11.sql-live-windows` を `accepted` へ更新する。
