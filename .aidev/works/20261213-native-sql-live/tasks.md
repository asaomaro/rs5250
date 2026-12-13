# Tasks: 実機 IBM i (PUB400) SQL 準備・実行・行/LOB取得・取消検証

- [x] T1: Linux x86_64 と Windows 11 x86_64 で `scripts/hostserver-database-live.py` により `read_only`・`lob`・`cancel` を各 2 ラウンド実機 PUB400 検証し、固定メタデータ証跡と進捗更新を完了する
      対象: `.aidev/works/20261213-native-sql-live/test-result.md`, `docs/migration/progress.json`, `docs/migration/progress.md`
      壊れ得る操作: なし（既存コード未変更）
      確認: `scripts/hostserver-database-live.py`（Linux/Windows 各 3 シナリオ×2 ラウンド）、`scripts/migration-progress.py --check`、`scripts/tests/test_migration_progress.py`
      AC: AC1, AC2, AC3, AC4
