# 仕様策定: 20261211-native-resource-benchmark-linux

## 設計方針
- 事前調査（`research.md` 1〜3 節）に基づき、Linux `/proc`（`status` / `smaps_rollup` / `fd` / `comm`）で `ts5250-desktop` をルートとする全プロセスツリー（親＋`WebKitWebProcess` / `WebKitNetworkProcess` 等全子孫）の総資源を直接計測する `scripts/native-resource-benchmark-linux.py` を実装する。
- 製品コードの最適化は行わず（明確なリーク・回収不全が見つかった場合のみ最小修正）、実測結果と運用目標・制約・未計測範囲を `docs/reference/native-resource-operations-linux.md` に記録し、独立点検後に `docs/migration/policy.md` に従い `T6.idle-linux`・`T6.active-linux`・`T6.long-run-linux` のみを受入済みへ更新する。

## 変更設計

### 1. 全プロセスツリー資源計測ハーネス（`scripts/native-resource-benchmark-linux.py`）
- 実行前提: Linux 専用、Node 無し PATH（一時空ディレクトリ、`shutil.which` で `node`/`npm`/`npx` 不在を検証）、専用 Xvfb（`--xvfb`、`scripts/terminal-webview-smoke.py` の `display_server` 再利用）、`--desktop`（既定 `target/debug/ts5250-desktop`）・`--server`（既定 `target/debug/ts5250-server`）・`--web-root`（既定 `web`）。
- プロセスツリー集計関数 `sample_process_tree(root_pid)` と終了後残存検査 `assert_no_residual_processes(root_pid, observed_pids)`:
  - `ts5250-desktop` は `start_new_session=True`（独立プロセスグループ `pgid == root_pid`）で起動する。
  - `/proc/<pid>/status` の `PPid:` を全数字エントリから走査し、`root_pid` から到達可能な全子孫 PID 集合を BFS で構築するとともに、計測中に観測した全プロセスの `(pid, starttime)`（`/proc/<pid>/stat` 第 22 フィールド）を `observed_pids` へ蓄積する。
  - 各 PID について `comm`・`VmRSS`（kB）・`Pss`（`/proc/<pid>/smaps_rollup` の `Pss:` kB、読取不可時は `None`）・`Threads`・`/proc/<pid>/fd` 件数を集計する。合計 `pss_kb` は 1 プロセスでも `Pss` が `None` なら合計も `None` とし（無警告の部分合算を禁止）、合計 `process_count`・`rss_kb`・`pss_kb`・`fd_count`・`thread_count` とプロセス名別内訳を返す。
  - 終了後の残存検査 `assert_no_residual_processes(root_pid, observed_pids)` は、`observed_pids` の全 `(pid, starttime)` が終了済み（`/proc/<pid>` が不在、または `/proc/<pid>/stat` の `starttime` が変化し別プロセスへ再利用されていること）であり、かつ `/proc/*/stat` 上で `pgrp == root_pid` のプロセスが 0 件であることを最大 5 秒待機して検証する（孤児化・再親付けされた `WebKitWebProcess` 等の残存も見逃さない）。
- 3 シナリオ（各ラウンドごとに独立した一時 `--state-dir` を `account-init` で初期化）:
  1. **`idle`（既定 3 ラウンド、引数 `--idle-rounds`）**:
     - `ts5250-desktop --web-root <web> --accounts --state-dir <state> --smoke-test` を起動し、`server-ready` までの時間（`server_ready_ms`）と `authority-ui` (`role == 'guest'`) までの時間（`ui_ready_ms`）を計測する。
     - 起動直後（`after_ready`）と 5 秒待機後（`after_idle_5s`）の `sample_process_tree` を記録する。
     - `SIGTERM` で通常終了（終了コード `0`）し、HTTP 待受け閉鎖（`assert_closed`）および `assert_no_residual_processes(root_pid, observed_pids)` による残存プロセス 0 を検証する。
  2. **`active`（既定 2 ラウンド、引数 `--active-rounds`）**:
     - 起動・`testadmin` サインイン後、個人設定へ 5250 表示（CCSID 37）と 5250 SCS プリンター（CCSID 939, `output_mode: 'confirm'`）を保存する。
     - 合成 5250 表示ホストと合成 5250 SCS プリンターホストへ同時接続し、5250 へ `AB`/`XY` `commit_draft`＋`Enter` AID を送信、プリンターで SCS 2 ページ帳票受信＋`/preview`・`/file` 取得＋明示 EOJ `written` を完了し、操作中（`during_active`）の `sample_process_tree` を記録する。
     - 両ハンドルを `DELETE` で切断し、ログアウト（`DELETE /api/access/sessions/current`）＋ 2 秒静定後（`after_logout`）の `sample_process_tree` および両合成ホストの TCP EOF を検証する。
     - `SIGTERM` 通常終了（終了コード `0`）・HTTP 待受け閉鎖・`assert_no_residual_processes(root_pid, observed_pids)` による残存プロセス 0 を検証する。
  3. **`long-run`（既定 2 ラウンド、引数 `--long-run-rounds`、各 5 サイクル×4 系統＝計 20 セッション）**:
     - 起動・`testadmin` サインイン後、個人設定へ 4 系統（5250・TN3270・VT・5250 SCS プリンター）を保存し、サイクル前（`baseline`）の `sample_process_tree` を記録する。
     - 5 サイクル連続で 4 系統すべてを同時接続・操作（5250 `commit_draft`+`Enter`、TN3270 `text`+`aid`、VT `text`+`resize`、5250 プリンター SCS `/preview`+`/file`+EOJ `written`）・`DELETE` 切断し、全ホスト TCP EOF と各サイクル終了時の `sample_process_tree` を記録する（計 20 セッション）。
     - 全サイクル完了後、ログアウト＋5 秒静定（`after_settle_5s`）の `sample_process_tree` を記録し、サイクル 1 終了後とサイクル 5 終了後・静定後の FD 増加が有界（`after_settle_5s.fd_count <= baseline.fd_count + 16`、かつサイクル 5 とサイクル 1 の FD 差が `<= 16`）であることを検証する。
     - `SIGTERM` 通常終了（終了コード `0`）・HTTP 待受け閉鎖・`assert_no_residual_processes(root_pid, observed_pids)` による残存プロセス 0 を検証する。
- 全シナリオの計測結果を構造化 JSON（秘密・実ホスト識別子を含まない）として stdout へ出力する。

### 2. Linux 実運用条件・制約ドキュメント（`docs/reference/native-resource-operations-linux.md`）
- 計測コマンド・計測環境（カーネル・CPU・WebKitGTK/Xvfb・ソフトウェアレンダリング・`debug` バイナリ）・各シナリオの反復実測値（全ラウンドの値・中央値・最大値・回収後差分）を記録する。
- Linux 実運用目標（起動時間・アイドル/操作中メモリ・FD 回収上限・終了時プロセス回収）と制約（`debug` ビルド測定であること、Xvfb ソフトウェア描画と実 GPU 環境の差、Windows WebView2・実機長時間運転は未確認）を明記する。

### 3. 無退行検証と進捗台帳更新（`docs/migration/progress.json` / `progress.md`）
- `DISPLAY=:98 aidev smoke`（`.aidev/config.yml` の 19 本）の通過を確認する。
- `docs/migration/policy.md:31-46` に従い、計測スクリプト・実測記録・運用ドキュメント・独立 `cross` 点検をコミット確定したうえで前回スナップショット `docs/migration/snapshots/before-20261212-t6-linux.json` を保存し、`docs/migration/progress.json` の `T6.idle-linux`・`T6.active-linux`・`T6.long-run-linux`（各 `1/6`・合計 `1/2`）のみを受入済みへ更新し、`python3 scripts/migration-progress.py --write`・`--check`・`python3 -I scripts/tests/test_migration_progress.py` を通過させる。`T6.*-windows` や他未検証経路は変更しない。

## AC と設計の対応
- AC1: 変更設計 1（`idle` 3 ラウンド反復計測・起動時間・全プロセスツリー RSS/PSS・FD・スレッド・`SIGTERM` 後プロセス/待受け 0）
- AC2: 変更設計 1（`active` 2 ラウンド反復計測・5250 表示＋SCS プリンター操作ピーク・切断/ログアウト後資源・ホスト TCP EOF・`SIGTERM` 後プロセス/待受け 0）
- AC3: 変更設計 1（`long-run` 2 ラウンド×5 サイクル×4 系統＝各 20 セッション・ホスト全 EOF・FD リーク不在・5 秒静定後回収・`SIGTERM` 後プロセス/待受け 0）
- AC4: 変更設計 2・3（`docs/reference/native-resource-operations-linux.md` 作成および `DISPLAY=:98 aidev smoke` 19 本無退行確認）
- AC5: 変更設計 3（前回スナップショット保存・`T6.idle-linux` / `T6.active-linux` / `T6.long-run-linux` のみ受入済み更新・`migration-progress.py --write/--check`・`test_migration_progress.py`）
