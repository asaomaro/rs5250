# 事前調査: 20261211-native-lifecycle-linux

## 原典・現行実装の確認結果

### 1. `--state-dir` 排他所有と二重起動（`crates/server/src/settings/disk.rs:72-91`）
- `Disk::open(root)` は `settings.lock` に対して OS ファイルロック（`lock.try_lock()`）を取得する。
- 1 台目が同一 `--state-dir` を保持している間に 2 台目が起動すると、`TryLockError::WouldBlock` により `SettingsError::StorageBusy` を返し、2 台目はサーバーを起動せず固定エラー状態（`status-visible`）を表示して安全に終了できる。1 台目の HTTP 待受けと接続中端末には干渉しない。
- 1 台目が `SIGKILL` で強制終了すると、Linux カーネルが `settings.lock` のファイルロック・HTTP 待受けソケット・ホスト側 TCP ソケットをすべて即座に解放するため、3 台目の再起動で古いロックファイルによる起動不能は起きず、保存済み設定がそのまま復元される。

### 2. デスクトップ終了・異常起動プローブ（`crates/desktop/src/main.rs:260-330`, `scripts/native-smoke.py:185-213`）
- `ts5250-desktop --smoke-test` は `server-ready`・`webview-ready`・`window-ready`・`status-visible` の固定 JSON イベントを stdout へ出力する。
- 必須資産不足（存在しない `--web-root`）および二重起動による `StorageBusy` はいずれも `status-visible` を出してプロセスが生存したまま終了要求（`SIGTERM`）で終了コード 0 となる。
- `early-exit` は `window-ready` 後に `SIGTERM` でサーバー起動前でも終了コード 0・listener 非残存を確認できる。

### 3. 実端末接続・設定保存・ホスト EOF の検証基盤（`scripts/terminal-webview-smoke.py`, `scripts/native-smoke.py`）
- `ts5250-server account-init --state-dir <dir> --user testadmin` でアカウント初期化後、`ts5250-desktop --web-root web --accounts --state-dir <dir> --smoke-test` を専用 Xvfb + Node 無し PATH で起動できる。
- 同一 origin の HTTP API（`POST /api/access/sessions`, `GET/PUT /api/settings`, `POST /api/terminals`, `GET /api/terminals/{handle}`, `POST /api/terminals/{handle}/input`, `DELETE /api/terminals/{handle}`）と合成 5250 TCP ホストを組み合わせることで、実 WebView 起動・アカウント認証・設定保存・実端末接続中 `SIGTERM`・二重起動 `StorageBusy`・クラッシュ直前新規保存＋`SIGKILL`・同一 `--state-dir` 再起動後の復元と新規 5250 接続/AID まで一連に検証できる。

### 4. 移行進捗台帳（`docs/migration/progress.json`, `docs/migration/policy.md`）
- `T5.lifecycle-linux`（重み `1/15`、linux x86_64）の受入条件: 「実端末接続中の通常終了、二重起動、サーバー異常、デスクトップクラッシュと新規保存の保全をOS上で一連に確認する。」
- 実装・結合検証・独立レビューを先にコミット確定し、前回スナップショットを保存してから `T5.lifecycle-linux` のみ受入済みへ更新する。
