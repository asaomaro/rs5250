# 仕様策定: 20261211-native-lifecycle-linux

## 設計方針
- 事前調査（`research.md` 1〜3 節）で確認したとおり、`ts5250-desktop`（`crates/desktop/src/main.rs:260-330`）と `ts5250-server`（`crates/server/src/settings/disk.rs:72-91`）は `--state-dir` の `settings.lock` 排他所有（`SettingsError::StorageBusy`）、異常起動時の `status-visible` 表示、終了時・異常終了時の資源解放を実装済みである。
- 不要な製品コード変更を行わず、Linux OS 上で全状態遷移を一連に検証する `scripts/native-lifecycle-linux.py` を新設し、検証で欠陥が見つかった場合のみ最小限の修正を行う。
- 全検証と独立点検の完了後、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` / `docs/migration/progress.md` の `T5.lifecycle-linux` を受入済みへ更新する。

## 変更設計

### 1. Linux 寿命・保全統合検証スクリプト（`scripts/native-lifecycle-linux.py`）
- 実行前提: Linux 専用、Node 無し PATH（`PATH=/no-node-runtime` または一時空ディレクトリ）、専用 Xvfb（`--xvfb` 引数、`scripts/terminal-webview-smoke.py` と同様の `display_server` 管理）、`--desktop`（既定 `target/debug/ts5250-desktop`）・`--server`（既定 `target/debug/ts5250-server`）・`--web-root`（既定 `web`）。
- 1 回の実行で 2 ラウンド連続検証を行い、各ラウンドごとに独立した一時 `--state-dir` を作成して `ts5250-server account-init --state-dir <state> --user testadmin` を実行する（1 ラウンド内では全 4 フェーズが同一 `<state>` を共有し、ラウンド間では状態を分離する）:
  1. **フェーズ 1（実端末接続中の通常終了）**:
     - 1 台目の `ts5250-desktop --web-root <web> --accounts --state-dir <state> --smoke-test` を起動し、`server-ready`・`authority-ui` (`role == 'guest'`、`crates/desktop/src/main.rs:216-244` の `webview-ready` 後に起動) を確認する。
     - 同一 origin API で `testadmin` サインイン → 個人設定へシステム `primary`（合成 5250 ホスト宛）・セッション `main`（5250, CCSID 37）を新規保存（`PUT /api/settings?scope=personal`）。
     - `POST /api/terminals` で `main` を開き、合成 5250 ホストが初期画面を送出して `GET /api/terminals/{handle}` が `open`・入力可能（`!locked`）になることを確認する。
     - 端末を切断せず接続中のまま `ts5250-desktop` へ `SIGTERM` を送り、終了コード `0`・HTTP 待受け閉鎖（`connect_ex != 0`）・合成 5250 ホスト側 TCP ソケット EOF（`recv(1) == b''`）を確認する。
  2. **フェーズ 2（二重起動の排他制御）**:
     - 同一 `<state>` で 1 台目を再起動し、`testadmin` サインイン・フェーズ 1 で保存した `primary`/`main` が復元されていることを確認し、再び合成 5250 ホストへ実端末接続する。
     - 1 台目が実端末接続中のまま、同一 `<state>` を指定して 2 台目の `ts5250-desktop` を起動する。
     - `crates/server/src/settings/disk.rs:88` の `StorageBusy` により、2 台目が `server-ready` を出さずに `status-visible` を表示すること、かつ `SIGTERM` で終了コード `0` で終了することを確認する。
     - 2 台目終了後も 1 台目の HTTP 待受け（`GET /healthz` 200）と接続中 5250 端末（`GET /api/terminals/{handle}` `open`）が継続していることを確認する。
  3. **フェーズ 3（クラッシュ直前の新規保存・`SIGKILL` クラッシュ・再起動復元と AID 完了）**:
     - 接続中の 1 台目で、さらに 2 件目の保存設定（システム `after-crash`・セッション `secondary`）を新規保存（`PUT /api/settings?scope=personal`）し HTTP `200` を確認する。
     - 直後に 1 台目へ `SIGKILL` を送り強制終了させる（終了コード `-9`）。
     - Linux カーネルによる回収として、1 台目の HTTP 待受け閉鎖（`connect_ex != 0`）と合成 5250 ホスト側 TCP ソケット EOF（`recv(1) == b''`）を確認する。
     - 同一 `<state>` で 3 台目の `ts5250-desktop` を再起動し、`settings.lock` の残留で詰まらず `server-ready`・`webview-ready` に到達することを確認する。
     - `testadmin` でサインインし、`GET /api/settings?scope=personal` でフェーズ 1 の `primary`/`main` とクラッシュ直前の `after-crash`/`secondary` の両方が破損なく保持されていることを確認する。
     - `secondary` へ新たに 5250 端末接続し、1 欄目へ `AB`（EBCDIC `c1c2`）・2 欄目（非表示欄）へ `XY`（EBCDIC `e7e8`）を 1 回の `draft`＋`Enter` AID で送信して合成ホスト側で両バイト列（`c1c2` および `e7e8`）を受信確認したのち、通常終了（`SIGTERM`、終了コード `0`、待受け閉鎖、ホスト EOF）を確認する。
  4. **フェーズ 4（サーバー異常起動の固定エラーと資源回収）**:
     - `scripts/native-smoke.py:185-200` と同手順で、`early-exit`（`window-ready` 後に即 `SIGTERM` → 終了コード `0`・listener 非残存）と `missing-assets`（存在しない `--web-root` → `status-visible` 表示・生存維持・`SIGTERM` で終了コード `0`）を同一スクリプト内で検証する。
- 全フェーズ成功時に 1 ラウンドにつき 1 行の固定 JSON 証跡（秘密・実ホスト情報なし）を出力する。

### 2. 既存機能の無退行検証
- 専用 Xvfb（`DISPLAY=:98`）上で `.aidev/config.yml` の `aidev smoke`（19 本、`20261210-native-vue-webview-hpt/test-result.md` 実績）を実行し全件通過を確認する。
- 再利用 Vue の全 Bun テスト（`PATH=/no-node-runtime <Bun> test ui/test/`、11 ファイル 44 本、`20261210-native-vue-webview-hpt/test-result.md` 実績）の通過を確認する。

### 3. 進捗台帳の更新（`docs/migration/progress.json` / `docs/migration/progress.md`）
- `docs/migration/policy.md:31-46` に従い、変更設計 1・2 の実装・2 回連続検証・無退行検証・独立点検をコミット確定したうえで、変更前の `docs/migration/progress.json` を `docs/migration/snapshots/before-20261211-lifecycle-linux.json` へ保存し、`T5.lifecycle-linux`（重み `1/15`）のみを `accepted` へ更新する。
- `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` を通過させる。
- `T5.lifecycle-windows` や他未検証経路は変更しない。

## AC と設計の対応
- AC1: 変更設計 1（フェーズ 1: 実端末接続中の `SIGTERM` 通常終了・終了コード `0`・HTTP 待受け閉鎖・合成ホスト TCP EOF、2 ラウンド連続）
- AC2: 変更設計 1（フェーズ 2: 同一 `--state-dir` 二重起動時の `settings.lock` / `StorageBusy` による `status-visible` 表示・サーバー未起動・安全終了・1 台目継続）
- AC3: 変更設計 1（フェーズ 3: クラッシュ直前新規保存・`SIGKILL`・HTTP/TCP 回収・同一 `--state-dir` 再起動での両設定復元と新規 5250 接続/AID 成功、およびフェーズ 4: `early-exit`/`missing-assets` 異常起動検証）
- AC4: 変更設計 2（既存 `aidev smoke` 19 本・Vue 44 本テストの無退行確認）
- AC5: 変更設計 3（前回スナップショット保存・`T5.lifecycle-linux` のみ更新・`migration-progress.py --write/--check`・`test_migration_progress.py`）
