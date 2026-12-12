# Requirements — `20261212-native-resource-benchmark-windows`

## 目的
移行進捗台帳（`docs/migration/progress.json`）の Windows x86_64 全プロセス資源計測経路（`T6.idle-windows`, `T6.active-windows`, `T6.long-run-windows`）について、現行 Rust 製品（`ts5250-desktop.exe` + Microsoft Edge WebView2 全子プロセス）の待機・起動、端末・帳票操作、および多接続・反復運転の総資源（Working Set・Private Bytes・ハンドル数・スレッド数・起動時間・終了後残存プロセス）を Node.js なし PATH で反復実測し、条件・運用目標・制約を記録して独立確認・受入を完了する。

## 対象範囲
- 対象経路:
  - `T6.idle-windows`（重み `1/6`）
  - `T6.active-windows`（重み `1/6`）
  - `T6.long-run-windows`（重み `1/6`）
- 対象 OS / アーキテクチャ: Windows x86_64 MSVC（`x86_64-pc-windows-msvc`）
- 新規作成・更新対象:
  - `scripts/native-resource-benchmark-windows.py`（native Windows Python `py -3 -I` + Win32 `ctypes` 標準ライブラリのみ）
  - `docs/reference/native-resource-operations-windows.md`（計測条件・反復実測値・運用目標・制約・未確認範囲）
  - `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/before-20261212-resource-benchmark-windows.json`
- 対象外:
  - メモリ削減を採用ゲートにすること（`AGENTS.md` 規約どおり Tauri 採用済み、実運用条件と回収安定性の把握が目的）
  - 実 IBM i ホストに対する数時間〜数日規模の連続運転
  - release ビルド最適化チューニング

## 受け入れ基準（AC）

- [ ] AC1: （Windows 全プロセスツリー計測ハーネス）Python 3 標準ライブラリ（Win32 `ctypes` 含む）のみを用いる `scripts/native-resource-benchmark-windows.py` により、Node なし PATH（`C:\Windows\System32;C:\Windows`）で `ts5250-desktop.exe`（内蔵 Rust サーバー＋Tauri/WebView2）および配下の全 `msedgewebview2.exe` 子プロセスを一括集計し、Working Set・Private Bytes・ハンドル数・スレッド数・起動時間（`server_ready_ms`, `ui_ready_ms`）・終了後残存プロセス 0 件・HTTP 待受け閉鎖を検証できること。
- [ ] AC2: （待機・起動 `idle` の反復計測）`scripts/native-resource-benchmark-windows.py` の `idle` シナリオを同条件で 2 回以上（既定 3 ラウンド）実行し、起動到達時間・5 秒待機後の全プロセスツリー資源・通常終了（`WM_CLOSE`）後の残存プロセス 0 件および HTTP 待受け閉鎖を確認・記録すること。
- [ ] AC3: （端末・帳票操作 `active` の反復計測）`scripts/native-resource-benchmark-windows.py` の `active` シナリオを同条件で 2 回以上（既定 2 ラウンド）実行し、5250 表示＋5250 SCS プリンター同時操作（AID・プレビュー・ファイル取得・明示 EOJ・切断・ログアウト）中の全プロセス資源、切断後静定、全合成ホスト EOF、終了後残存プロセス 0 件を確認・記録すること。
- [ ] AC4: （多接続・反復運転 `long-run` の回収計測）`scripts/native-resource-benchmark-windows.py` の `long-run` シナリオを同条件で 2 回以上（既定 2 ラウンド×5 サイクル×4 系統: 5250・TN3270・VT・5250 SCS プリンター＝各ラウンド 20 セッション・計 40 セッション）実行し、サイクル間のハンドル回収安定性・5 秒静定後の資源・全合成ホスト EOF・終了後残存プロセス 0 件を確認・記録すること。
- [ ] AC5: （運用条件文書・証跡・独立最終レビュー・台帳更新）`docs/reference/native-resource-operations-windows.md` に環境条件・全ラウンド実測表・運用目標・制約および未確認範囲（debug ビルド・合成対向・実機長時間運転未実施）を記録し、対象バイナリ SHA-256 と検証証跡を `task-results.md` / `test-result.md` へ残したうえで独立最終レビューの承認を得て、前回スナップショット保存後に `docs/migration/progress.json` の `T6.idle-windows`, `T6.active-windows`, `T6.long-run-windows` を受入済みへ更新し、`migration-progress.py --write` / `--check` および `test_migration_progress.py` を通過させること。
