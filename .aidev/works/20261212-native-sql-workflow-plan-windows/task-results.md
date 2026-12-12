# Task Results — `20261212-native-sql-workflow-plan-windows`

- 対象 HEAD: `f857cb1`（製品ソース変更なし）
- 実行環境: native Windows x86_64 MSVC (`cargo 1.100.0`), native Windows Python (`C:\Windows\py.exe -3`, Python 3.14.0), Windows NTFS target-dir `C:\Users\makku\AppData\Local\Temp\rs5250-win-target`
- `hostserver_database_probe.exe` SHA-256: `3fb9ceeb8f0992b16830b6d22f8cd6630afd018d2c6d6103476db376a4dace15`

## T1: Windows MSVC ビルド + `--all-targets` 全試験 (AC1)
1. `cargo.exe build -j 4 -p ts5250-hostserver --features client --examples --offline --locked --target-dir C:\Users\makku\AppData\Local\Temp\rs5250-win-target`
   - 終了コード: `0`（49.46s、警告 0）
2. `cargo.exe test -j 4 -p ts5250-hostserver --features client --all-targets --offline --locked --target-dir C:\Users\makku\AppData\Local\Temp\rs5250-win-target`
   - 終了コード: `0`（lib 398 passed / 0 failed、integration・example unit tests 全通過、うち `hostserver_database_probe` 9 passed / 0 failed）

## T2: native Windows Node なし固定対向結合検証 (AC2, AC3)
- すべて native Windows PowerShell（WSL Python kill relay 不使用）、`$env:PATH = "C:\Windows\System32;C:\Windows"` で実行:
1. `hostserver_database_probe.exe --self-check`
   - 終了コード: `0`
   - 出力: `{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel","workflow","plan"],"version":1}`
2. `C:\Windows\py.exe -3 -I scripts\tests\test_hostserver_database_live.py`
   - 終了コード: `0`（`Ran 12 tests in 0.388s — OK`）
3. `C:\Windows\py.exe -3 -I scripts\tests\test_hostserver_database_probe.py C:\Users\makku\AppData\Local\Temp\rs5250-win-target\debug\examples\hostserver_database_probe.exe`
   - 終了コード: `0`
   - 出力: `{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 9, "cancel_cases": 2, "workflow_cases": 3, "plan_cases": 4, "passed": 22, "nodefree_child": true}`
