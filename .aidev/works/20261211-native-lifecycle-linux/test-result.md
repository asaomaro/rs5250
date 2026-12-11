# テスト結果: 20261211-native-lifecycle-linux

## 対象
- ブランチ: `feature/native-lifecycle-linux`
- 対象 HEAD: `ed500cd`（進捗台帳 `source_revision`: `d4620f1b80f5fd942d387bc5a7138c4ceef8461e`）
- 変更範囲: `scripts/native-lifecycle-linux.py`, `docs/migration/{progress.json,progress.md,snapshots/before-20261211-lifecycle-linux.json}`
- 未変更: `crates/`・`web/`・`ui/src/`（製品コード無改変）、`AGENTS.md`、`.aidev/requests/20261205-web-reuse-audit.md`

## 実行結果
1. Linux デスクトップ寿命・二重起動・クラッシュ後復元の一連検証（Node 無し PATH・専用 Xvfb・2 ラウンド連続）:
   - `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/native-lifecycle-linux.py --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`
   - 結果: exit 0（2 ラウンド連続全項目 `true`、`os: "linux"`, `no_node_path: true`, `active_terminal_normal_exit: true`, `duplicate_launch_storage_busy: true`, `crash_save_preserved_and_reopened: true`, `post_crash_5250_aid_wire: true`, `abnormal_startup_recovered: true`）
2. 再利用 Vue 単体・契約・provenance テスト:
   - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/`
   - 結果: exit 0（44 pass / 0 fail / 1103 expect）
3. 進捗台帳の生成・検査・回帰テスト:
   - `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
   - 結果: `OK 67.3% / full 50.0%`（`T5.lifecycle-linux` +1/15 のみ受入済みへ更新、前回スナップショット `docs/migration/snapshots/before-20261211-lifecycle-linux.json` 保存）、12 tests OK
4. 全体 smoke（専用 Xvfb `DISPLAY=:98`）:
   - `DISPLAY=:98 aidev smoke`
   - 結果: `smoke: pass (exit 0, 19 本)`

## 未検証の穴（明示）
- Windows（WebView2）での寿命・二重起動・クラッシュ後復元（`T5.lifecycle-windows` は `remaining` のまま保持）
- 実機 IBM i 接続中の終了・再接続
- OS IME・保存ダイアログ・印刷ダイアログ（別経路）
- 通常配信先 `web/` の `ui/dist` への切替
