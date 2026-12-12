# Test Result — `20261212-native-sql-workflow-plan-windows`

- 対象 HEAD: `f857cb1`（製品ソース変更なし）
- `hostserver_database_probe.exe` (Windows x86_64 MSVC) SHA-256: `3fb9ceeb8f0992b16830b6d22f8cd6630afd018d2c6d6103476db376a4dace15`

## 受け入れ基準（AC）検証結果

| AC | 検証内容 | コマンド（抜粋） | 結果 |
|---|---|---|---|
| AC1 | Windows MSVC examples ビルド + 全ターゲット試験 | `cargo.exe build/test -j 4 -p ts5250-hostserver --features client --examples / --all-targets --offline --locked --target-dir C:\Users\makku\AppData\Local\Temp\rs5250-win-target` | PASS (`exit 0`, 警告 0, lib 398 passed + 全統合/example 試験 passed) |
| AC2 | Node なし native Windows self-check / live 契約試験 / 合成 TCP loopback 結合試験 | `$env:PATH="C:\Windows\System32;C:\Windows"` 下で `hostserver_database_probe.exe --self-check`, `py.exe -3 -I scripts\tests\test_hostserver_database_live.py`, `py.exe -3 -I scripts\tests\test_hostserver_database_probe.py <exe>` | PASS (`exit 0`, 6 scenarios, 12 tests OK, 22 cases passed: `workflow_cases: 3`, `plan_cases: 4`, `nodefree_child: true`) |
| AC3 | 証跡記録・独立最終レビュー・台帳更新 | 本ファイル + `task-results.md` + 独立最終レビュー + `progress.json` 更新 | PASS（独立最終レビュー後に台帳更新） |

## 境界・未確認範囲
- 本検証は native Windows x86_64 MSVC における固定対向（合成 TCP loopback）検証であり、実 IBM i ホスト接続・実機 QSYS2.DUMP_PLAN_CACHE / SQL Plan Cache 実行の確認とは区別する。
- 秘密・資格情報・実機本文は一切出力・記録していない。
