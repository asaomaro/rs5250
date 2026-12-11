# タスク検証

## T1: Linux 実 WebView HPT 検証（`scripts/terminal-webview-smoke.py --printer --printer-hpt`）
- `scripts/terminal-webview-smoke.py` に `--printer-hpt`・`printer_hpt_host`・`verify_printer_hpt` を追加（`transform_to: "*HP4"`, `output_mode: "confirm"`）
- 実行: `LD_LIBRARY_PATH=/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop --web-root web --account-server target/debug/ts5250-server --printer --printer-hpt --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb`
  - 結果: exit 0（2 回連続成功、`engine: "webkitgtk"`, `node_tools_removed_from_path: true`, `printer_hpt_no_preview: true`, `printer_hpt_file_saved: true`, `printer_hpt_bytes_exact: true`, `printer_hpt_written_and_cancel_wire: true`, `printer_hpt_disconnect_and_logout_cleared: true`, `fixture_filename: "ts5250-report-1.prn"`）
- SCS 回帰: 同 `--printer --printer-download-only`
  - 結果: exit 0（2 回連続成功、`fixture_filename: "ts5250-report-1.html"`）
- 製品コード（`crates/`・`web/`）への修正不要を確認

## T2: 再利用 Vue の実 HTTP HPT 検証（`scripts/native-vue-client-smoke.py`）
- `scripts/native-vue-client-smoke.py` に 5 系統目の合成対向 `listener_printer_hpt` を追加し、`ui/test/native-session-live.ts` で `transform_to: "*HP4"`, `output_mode: "confirm"` の保存プリンターを `openNativePrinter` で接続し、`format === 'host_transformed'`・`pages === null`・`/preview` 404・`/file` 不透明バイト一致・`decideNativePrinter(..., 'cancel')` 後の `judgment === 'cancelled'` / `available === false` / `/file` 404・ログアウト時のソケット EOF とストア消去を検証
- 実行: `python3 scripts/native-vue-client-smoke.py --server target/debug/ts5250-server --bun /tmp/rs5250-vue-research/bun-linux-x64/bun`
  - 結果: exit 0（全 12 項目 `true`、`printer_hpt_file_cancel_eoj: true`, `node_absent: true`）
- 実行: `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/`
  - 結果: exit 0（44 pass / 0 fail / 1103 expect）

## T3: 進捗台帳更新（`T13.printer-hpt-linux`）と回帰確認
- `cross` 独立点検（round 1 指摘 3 件を `d7a5d84` で修正・Linux 実 WebView 2 回連続再検証・round 2 `CHECK ok / FINDINGS 0` を `e2ad86c` でコミット確定）のうえで、前回スナップショットを `docs/migration/snapshots/before-20261211-printer-hpt-linux.json` に保存
- `docs/migration/progress.json` の `T13.printer-hpt-linux`（重み 1/56）を `accepted` へ更新（`source_revision`: `e2ad86c66d617f584bc81436e4ab9bbeb975d5aa`、`T13.printer-hpt-windows` や他未検証経路は未変更）
- `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`: `OK 66.9% / full 50.0%`、12 tests OK
