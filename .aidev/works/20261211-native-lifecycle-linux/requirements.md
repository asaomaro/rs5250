# 要件定義: 20261211-native-lifecycle-linux

## 背景・目的
- 移行進捗台帳 `docs/migration/progress.json` の `T5.lifecycle-linux`（`通常終了・二重起動・クラッシュ後の利用を確認する`、linux x86_64、重み 1/15）は、個別の起動・失効・正常閉鎖は合格済みだが、実端末接続中の通常終了・二重起動・サーバー異常・デスクトップクラッシュ後の再利用と新規保存データ保全を Linux OS 上で一連に確認する統合検証が未実施のため `remaining` となっている。
- 本 work では、Node 無し PATH 上の Linux 実 WebView（`ts5250-desktop` + 専用 Xvfb）と同一 `--state-dir`・合成 5250 ホスト対向を用いて、`T5.lifecycle-linux` の全状態遷移を一連の自動検証スクリプトとして実装・実証し、独立点検のうえで進捗台帳の `T5.lifecycle-linux` を受入済みへ更新する。

## スコープ
### 対象
1. Linux デスクトップ寿命・保全の統合検証スクリプト `scripts/native-lifecycle-linux.py` を新設し、Node 無し PATH・専用 Xvfb・同一 `--state-dir`（`--accounts` 初期化済み）上で以下の全遷移を一連に検証する:
   - **実端末接続中の通常終了**: `ts5250-desktop` を起動し、アカウントでサインイン・システム/セッション設定を新規保存・合成 5250 ホストへ端末接続した状態のままデスクトップを通常終了（`SIGTERM`）する。終了コード 0・HTTP 待受け閉鎖・合成ホスト側 TCP ソケット EOF（接続リーク無し）を確認する。
   - **二重起動**: 同一 `--state-dir` を指定して 1 台目を起動し実端末接続中の状態で、2 台目の `ts5250-desktop` を同時起動する。`settings.lock` の排他所有により 2 台目はサーバーを起動せず固定エラー表示（`status-visible`）で安全に終了し、2 台目の起動・終了後も 1 台目の HTTP 待受けと接続中端末が維持されることを確認する。
   - **サーバー異常**: `scripts/native-lifecycle-linux.py` 内で異常起動シナリオ（サーバー早期終了 `--smoke-test` 相当の異常終了・必須資産不足）を実行し、固定エラー表示と所有 listener・プロセス回収を確認する。
   - **デスクトップクラッシュと新規保存の保全・再利用**: 実端末接続中の 1 台目で新たな設定（例: 2 件目の保存システム・セッション）を新規保存した直後に 1 台目を `SIGKILL` で強制終了し、HTTP 待受けと合成ホスト側 TCP ソケットが両方回収（EOF）されることを確認する。続いて同一 `--state-dir` で 3 台目を再起動し、既存アカウントでサインイン・通常終了前の保存設定と `SIGKILL` 直前に新規保存した設定の両方が破損なく復元されていること・新たな 5250 端末接続と入力/AID 送信が成功すること・通常終了できることを確認する。
2. 検証中に製品側（`crates/desktop` / `crates/server`）の寿命・終了・保存保全に欠陥が見つかった場合のみ最小限の修正を行う。
3. 既存 `aidev smoke`（19 本）および Vue テストに退行がないことを確認する。
4. 全検証と独立点検の完了後、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T5.lifecycle-linux` のみを受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる。

### 対象外
- Windows（`T5.lifecycle-windows` は未検証のまま保持する）
- 実機 IBM i 接続、OS IME・保存ダイアログ・印刷ダイアログ（別経路）
- 通常配信先 `web/` の `ui/dist` への切替
- `AGENTS.md`・`.aidev/requests/20261205-web-reuse-audit.md` の変更

## 受け入れ基準（AC）
- [ ] AC1: `scripts/native-lifecycle-linux.py` が Node 無し PATH・専用 Xvfb 上で 2 回連続成功し、実端末接続中の通常終了で終了コード 0・HTTP 待受け閉鎖・合成ホスト TCP EOF を実証する。
- [ ] AC2: 同スクリプトで同一 `--state-dir` への二重起動が `settings.lock` 排他所有によりサーバー未起動・固定エラー表示（`status-visible`）で安全に終了し、2 台目終了後も 1 台目の待受けと接続中端末が継続することを実証する。
- [ ] AC3: 同スクリプト内でサーバー異常（早期終了・資産不足）の固定エラー表示と資源回収、ならびに実端末接続中の 1 台目で新規保存した直後の `SIGKILL` クラッシュ後に HTTP 待受け閉鎖・ホスト TCP EOF・同一 `--state-dir` 再起動での保存設定（通常終了前およびクラッシュ直前の新規保存）保全と新規 5250 接続/AID 成功を実証する。
- [ ] AC4: 既存 `aidev smoke`（19 本）および Vue テストに退行がない。
- [ ] AC5: `docs/migration/policy.md` に従い前回スナップショットを保存したうえで `T5.lifecycle-linux` のみ受入済みへ更新し、`migration-progress.py --check` と `test_migration_progress.py` が通り、未検証範囲（Windows・実機等）を明記する。
