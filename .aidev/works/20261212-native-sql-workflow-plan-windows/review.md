# Review — `20261212-native-sql-workflow-plan-windows`

- 独立最終レビュー担当: `research` サブエージェント (`3f5ff651-aeda-45d7-8710-bdd1b5a38f4c`)
- 判定: **APPROVED**（`MUST: 0 / SHOULD: 0 / NIT: 0`）
- 対象 HEAD: `f857cb1`（製品ソース変更なし）

## 確認結果
1. **AC1**: native Windows x86_64 MSVC（`cargo 1.100.0`）の `--target-dir C:\Users\makku\AppData\Local\Temp\rs5250-win-target` で `ts5250-hostserver --features client` の examples ビルド（警告 0）と `--all-targets` 全試験（lib 398 passed + 全統合/example 試験 passed）が通過していることを確認。`hostserver_database_probe.exe` の SHA-256 (`3fb9ceeb8f0992b16830b6d22f8cd6630afd018d2c6d6103476db376a4dace15`) も独立検証で一致。
2. **AC2**: WSL Python kill relay を使わず native Windows PowerShell / `C:\Windows\py.exe -3 -I`・Node なし PATH（`C:\Windows\System32;C:\Windows`）で `--self-check`（6 シナリオ）・`test_hostserver_database_live.py`（12 tests OK）・`test_hostserver_database_probe.py`（22 cases passed: `workflow_cases: 3`, `plan_cases: 4`, `nodefree_child: true`）がすべて終了コード 0 で通過したことを確認。
3. **AC3**: 固定対向検証と実 IBM i ホスト検証（`T11.sql-workflow-live-windows` / `T11.sql-plan-live-windows`）の境界が明確であり、秘密・資格情報・実機本文の混入なし。`T11.sql-workflow-api-windows` および `T11.sql-plan-api-windows` の受入台帳更新を承認。
