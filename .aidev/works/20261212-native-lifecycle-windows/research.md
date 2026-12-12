# Research — `20261212-native-lifecycle-windows`

## 1. 既存 Linux ライフサイクル検証（`scripts/native-lifecycle-linux.py`）との対応
- Linux 版では 4 フェーズを 2 ラウンド連続で検証している:
  1. Phase 1: 実 5250 接続中の通常終了 → HTTP 待受け閉鎖 + ホスト TCP EOF。
  2. Phase 2: 同一 `--state-dir` での 2 台目起動 → `settings.lock` 排他により `status-visible`（`server-ready` 未発火）→ 2 台目通常終了 → 1 台目 `/healthz` と接続中 5250 端末が継続。
  3. Phase 3: クラッシュ直前に新規設定（`after-crash` / `secondary`）を保存 → 強制終了 → HTTP 閉鎖 + ホスト EOF → 同一 `--state-dir` 再起動 → 両設定復元 + `secondary` 接続 + `commit_draft`（`AB`/`XY` + Enter `0xF1`）往復。
  4. Phase 4: 異常起動（`early-exit` および `missing-assets`）。

## 2. Windows 固有の検証条件
- `crates/server/src/settings/disk.rs` は Windows でも排他ファイルロック（`settings.lock`）および原子的設定保存を提供する。
- `ts5250-desktop.exe` は `CREATE_NEW_PROCESS_GROUP` 起動 + `CTRL_BREAK_EVENT` で終了コード `0` のクリーン終了、`process.kill()`（Win32 `TerminateProcess`）で非ゼロ強制終了（クラッシュ模擬）を再現できる。
- 既定 `--web-root` は既存 Vue.js ビルド資産 `ui/dist` とし、`vue-ready`（`vue: true, health: true`）および `vue-ui`（`role: "guest"`）を待つ。
- 既定バイナリパスは `%TEMP%\rs5250-win-target\debug\{ts5250-desktop.exe,ts5250-server.exe}`（環境非依存 `tempfile.gettempdir()`）とし、`PATH` は `C:\Windows\System32;C:\Windows`（Node なし）に固定する。
