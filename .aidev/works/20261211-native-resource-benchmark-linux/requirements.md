# 要件定義: 20261211-native-resource-benchmark-linux

## 背景・目的
- 移行進捗台帳 `docs/migration/progress.json` の T6（`全プロセスの反復計測と長時間運転を行い、採用済みTauriの実運用条件を記録する`）の Linux 3 経路（`T6.idle-linux`, `T6.active-linux`, `T6.long-run-linux`、各重み `1/6`・合計 `1/2`）は、旧 Node 時代の短期比較履歴のみであり、現行 Rust 単独製品（`ts5250-desktop` + WebKitGTK 全子プロセス）の反復実測と実運用条件・制約の文書化が未完のため `remaining` となっている。
- 本 work では、Node 無し PATH・専用 Xvfb 上の現行 Rust 製品（`ts5250-desktop` およびその全子プロセスツリー: `WebKitWebProcess` / `WebKitNetworkProcess` 等）を対象に、待機・起動（`idle`）、端末・帳票操作（`active`）、多接続・反復ソーク運転と回収（`long-run`）をそれぞれ同条件で 2 回以上反復計測するハーネス `scripts/native-resource-benchmark-linux.py` を整備・実行し、計測結果・運用目標・制約を `docs/reference/native-resource-operations-linux.md` に記録・独立確認したうえで、`T6.idle-linux`・`T6.active-linux`・`T6.long-run-linux` を受入済みへ更新する。

## スコープ
### 対象
1. **Linux 全プロセスツリー資源計測スクリプト（`scripts/native-resource-benchmark-linux.py`）**:
   - Linux `/proc` から対象 `ts5250-desktop` をルートとする全プロセスツリー（親＋全子孫プロセス）を列挙し、各時点のプロセス数・合計 RSS（`VmRSS`）・合計 PSS（`/proc/<pid>/smaps_rollup` の `Pss`、権限等で取得不可の場合は `null` を明記）・合計オープン FD 数・合計スレッド数・起動所要時間（ms）を計測する。
   - Node 無し PATH・専用 Xvfb・各ラウンド独立の一時 `--state-dir` で、以下の 3 シナリオを同条件で反復実行する（`idle` は 3 回以上、`active`・`long-run` は各 2 回以上）:
     - **`idle`（待機・起動）**: `ts5250-desktop --web-root web --accounts --state-dir <state> --smoke-test` の起動所要時間（`server-ready` / `authority-ui` 到達）、起動直後および 5 秒待機後の全プロセスツリー資源、通常終了（`SIGTERM`）後の残存プロセス 0・待受け閉鎖を確認する。
     - **`active`（端末・帳票操作）**: `testadmin` サインイン後、合成 5250 表示端末（画面受信＋`AB`/`XY` `commit_draft`＋`Enter` AID）と合成 5250 プリンター（SCS 2 ページ帳票受信＋`/preview`・`/file` 取得＋明示 EOJ `written`）を同時操作し、操作中ピークおよび切断・ログアウト後の全プロセスツリー資源・ホストソケット EOF、さらに通常終了（`SIGTERM`）後の残存プロセス 0・待受け閉鎖を確認する。
     - **`long-run`（多接続と反復運転の回収）**: 4 系統（5250・TN3270・VT・5250 SCS プリンター）を同時に接続・操作（入力/AID・プレビュー・EOJ）・切断するサイクルを 5 サイクル（計 20 セッション）連続実行し、各サイクル後および全切断・ログアウト後（5 秒静定）の RSS/PSS・FD 数・スレッド数の推移と回収（ホストソケット全 EOF・FD 非増加）を確認し、最後に通常終了（`SIGTERM`）後の残存プロセス 0・待受け閉鎖を確認する。
2. **実運用条件・制約ドキュメント（`docs/reference/native-resource-operations-linux.md`）**:
   - 計測環境（OS・CPU・WebKitGTK/Xvfb・ソフトウェアレンダリング条件・バイナリ種別 `debug`/`release`）、反復実測値（中央値・最大値・回収後差分）、Linux 実運用目標と制約（FD/メモリ上限・未計測範囲: Windows WebView2・GPU ハードウェア描画・実機長時間運転）を明記する。
3. **無退行確認と進捗台帳更新（`docs/migration/progress.json` / `progress.md`）**:
   - 計測・文書化・独立点検をコミット確定後、`docs/migration/policy.md` に従い前回スナップショットを保存して `T6.idle-linux`・`T6.active-linux`・`T6.long-run-linux` のみを受入済みへ更新し、`migration-progress.py --write` / `--check`・`test_migration_progress.py`・`DISPLAY=:98 aidev smoke` を通過させる。

### 対象外
- Windows（`T6.idle-windows`, `T6.active-windows`, `T6.long-run-windows` は未検証のまま保持する）
- 旧 Node 試作とのメモリ削減ゲート比較（`AGENTS.md`: メモリ削減を採用のゲートにしない）
- 製品コードのパフォーマンス最適化（計測で明確なリーク・回収不全が見つかった場合のみ最小修正）
- `AGENTS.md`・`.aidev/requests/20261205-web-reuse-audit.md` の変更

## 受け入れ基準（AC）
- [ ] AC1: `scripts/native-resource-benchmark-linux.py` が Node 無し PATH・専用 Xvfb 上で `idle` シナリオを 3 回以上反復計測し、起動所要時間・全プロセスツリー（親＋WebKit 子プロセス）の RSS/PSS・FD 数・スレッド数・終了後プロセス/待受け 0 を JSON 出力で実証する。
- [ ] AC2: 同スクリプトが `active` シナリオ（5250 表示＋5250 SCS プリンター操作）を 2 回以上反復計測し、操作中ピークと切断・ログアウト後の全プロセスツリー資源・ホスト TCP EOF、および `SIGTERM` 終了後の残存プロセス/待受け 0 を実証する。
- [ ] AC3: 同スクリプトが `long-run` シナリオ（4 系統同時×5 サイクル＝計 20 セッション＋全切断・ログアウト 5 秒静定）を 2 回以上反復計測し、サイクル間の FD リーク不在・ホスト TCP 全 EOF・メモリ推移と回収、および `SIGTERM` 終了後の残存プロセス/待受け 0 を実証する。
- [ ] AC4: `docs/reference/native-resource-operations-linux.md` に計測条件・反復実測値・運用目標・制約・未確認範囲（Windows・GPU・実機）が記録され、`DISPLAY=:98 aidev smoke`（19 本）に退行がない。
- [ ] AC5: `docs/migration/policy.md` に従い前回スナップショットを保存したうえで `T6.idle-linux`・`T6.active-linux`・`T6.long-run-linux` のみ受入済みへ更新し、`migration-progress.py --check` と `test_migration_progress.py` が通る。
