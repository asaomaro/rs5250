# Requirements — `20261212-native-sql-workflow-plan-windows`

## 目的
移行進捗台帳（`docs/migration/progress.json`）の `T11.sql-workflow-api-windows`（`windows x86_64`, 重み `1/40`: 「SQL取込・INSERT・バッチをnative API/probeで完了する」）および `T11.sql-plan-api-windows`（`windows x86_64`, 重み `1/40`: 「SQLプラン・キャッシュ・取得をnative API/probeで完了する」）が受入済みの状態になること。
具体的には、Windows x86_64 MSVC でビルドした `ts5250-hostserver`（`client` feature）および `hostserver_database_probe.exe` を native Windows Python（`py -3`）および Node なし PATH からローカル合成 TCP 対向へ結び、SQL 取込・INSERT・バッチおよび SQL プラン・キャッシュ・取得の対象操作・部分完了・期限/取消・後片付け・秘密非出力が確認できている状態を達成する。

## 対象範囲
1. **Windows MSVC ビルドと全ターゲット単体試験**:
   - Windows x86_64 MSVC の `cargo.exe` で `ts5250-hostserver`（`--features client --examples --offline --locked`）を Windows 専用 `--target-dir` へビルドし、Windows 固有のコンパイル警告・不具合があれば修正する。
   - Windows MSVC で `cargo.exe test -p ts5250-hostserver --features client --all-targets --offline --locked`（同一 `--target-dir`）を実行し、`workflow` / `plan` の非同期単体試験（部分完了・Future Drop 取消含む）および `hostserver_database_probe.exe` 単体試験を含む全件を通過させる。
2. **native Windows Python による compiled probe 固定対向結合検証**:
   - WSL Python の kill relay を使わず native Windows 環境で Windows 版 `hostserver_database_probe.exe` を Node なし PATH で直接実行し、`--self-check`（6 シナリオ: `read_only`, `lob`, `transaction`, `cancel`, `workflow`, `plan`）を通過させる。
   - native Windows Python（`py -3 -I`）から `scripts\tests\test_hostserver_database_live.py`（12 tests）および `scripts\tests\test_hostserver_database_probe.py <win-target>\debug\examples\hostserver_database_probe.exe`（22 cases：`workflow` 3 件 + `plan` 4 件を含む）を Node なしで実行し、すべて通過させる。
3. **検証証跡の記録・独立最終レビュー・台帳更新 (`docs/migration/progress.json`)**:
   - Windows 検証証跡を `task-results.md` および `test-result.md` に記録する。
   - 独立最終レビューの承認後に前回スナップショットを保存し、`docs/migration/progress.json` の `T11.sql-workflow-api-windows` および `T11.sql-plan-api-windows` を受入済みへ更新する。

## 対象外（未検証として明記）
- 実 IBM i ホストでの Windows 検証（`T11.sql-workflow-live-windows`, `T11.sql-plan-live-windows`）
- 別接続 `Database::cancel` 経由の `workflow`/`plan` 取消（`Future` drop による取消と `Deadline` 期限超過は検証対象）
- HTTP / MCP / WebView2 UI への SQL ワークフロー・プラン画面結線

## 受け入れ基準（AC）
- [ ] AC1: （Windows MSVC ビルド・全ターゲット試験）Windows x86_64 MSVC の `cargo.exe` で Windows 専用 `--target-dir` を用い、`ts5250-hostserver`（`--features client --examples --offline --locked`）のビルドおよび `cargo.exe test -p ts5250-hostserver --features client --all-targets --offline --locked`（`workflow`・`plan`・`hostserver_database_probe` を含む）がすべて通過する。
- [ ] AC2: （native Windows 固定対向結合検証）Node なし PATH の native Windows 環境で `hostserver_database_probe.exe --self-check`（6 シナリオ）が通過し、native Windows Python（`py -3 -I`）による `test_hostserver_database_live.py`（12 tests）および `test_hostserver_database_probe.py`（22 cases：`workflow` 3 件・`plan` 4 件の対象操作・部分完了・期限超過・後片付け・秘密非出力）がすべて通過する。
- [ ] AC3: （証跡記録・独立最終レビュー・台帳更新）Windows 検証証跡が `task-results.md` / `test-result.md` に記録され、独立最終レビューの承認後に前回スナップショットを保存したうえで `docs/migration/progress.json` の `T11.sql-workflow-api-windows` と `T11.sql-plan-api-windows` が受入済みへ更新されている。
