# タスク検証

## T1: Linux 実デスクトップ寿命・二重起動・クラッシュ後復元の一連検証（`scripts/native-lifecycle-linux.py`）
- `scripts/native-lifecycle-linux.py` を新設し、Node 無し PATH・専用 Xvfb・ラウンド別一時 `--state-dir` で以下 4 フェーズを 2 ラウンド連続検証:
  1. 実 5250 端末接続中の `SIGTERM` 通常終了（終了コード 0・HTTP 待受け閉鎖・合成 5250 ホスト TCP EOF）
  2. 同一 `--state-dir` 二重起動（`settings.lock` / `StorageBusy` により 2 台目はサーバー未起動・`status-visible` 表示・安全終了、1 台目の待受けと接続中端末は継続）
  3. 接続中の 1 台目で新規保存（`after-crash`/`secondary`）直後に `SIGKILL` 強制終了 → HTTP 待受け閉鎖・ホスト TCP EOF → 同一 `--state-dir` 再起動で `primary`/`main` と `after-crash`/`secondary` の両方復元＋`secondary` への 5250 接続・`AB`/`XY` `commit_draft`＋`Enter` AID の EBCDIC 受信（`c1c2`・`e7e8`）→ 通常終了
  4. サーバー異常起動（`early-exit`・`missing-assets`）の固定エラー表示と資源回収
- 実行: `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/native-lifecycle-linux.py --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`
  - 結果: exit 0（2 ラウンド連続全 7 項目 `true`）
- 無退行確認:
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/`: 44 pass / 0 fail / 1103 expect
  - `DISPLAY=:98 aidev smoke`: `smoke: pass (exit 0, 19 本)`
- 製品コード（`crates/`・`web/`・`ui/src/`）の変更不要を確認

## T2: 進捗台帳更新（`T5.lifecycle-linux`）と回帰確認
- 独立 `cross` 点検（`CHECK ok`、`d4620f1`）をコミット確定したうえで、前回スナップショットを `docs/migration/snapshots/before-20261211-lifecycle-linux.json` に保存
- `docs/migration/progress.json` の `T5.lifecycle-linux`（重み 1/15）のみを `accepted` へ更新（`source_revision`: `d4620f1b80f5fd942d387bc5a7138c4ceef8461e`、`T5.lifecycle-windows` や他未検証経路は未変更）
- `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`: `OK 67.3% / full 50.0%`、12 tests OK
