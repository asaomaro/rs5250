# Design: 20261213-native-program-business-live

## 1. 既存資産の再利用
- プローブ: 既存 `crates/hostserver/examples/hostserver_program_probe`（`--scenario queue`）をそのまま使用する。新規コード追加は不具合が観測された場合のみ最小限で行う（AC1）。
- ランナー: 既存 `scripts/hostserver-program-live.py` を Linux (`/usr/bin/python3 -I`) および Windows 11 (`C:\Windows\py.exe -3 -I`) で実行する（AC2, AC3）。
- 認証・秘密境界: `.env.pub400-verification.local` を `--env-file` / プロセス環境経由で渡し、出力には閉じたメタデータのみを記録する（AC4）。
