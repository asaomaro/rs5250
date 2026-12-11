# 事前調査: 20261211-native-resource-benchmark-linux

## 1. Linux `/proc` 計測環境の確認
- カーネル・アーキテクチャ: Linux 6.6.87.2-microsoft-standard-WSL2 (`x86_64`, 24 論理 CPU)。
- `/proc/<pid>/smaps_rollup` が読み取り可能であり、`Rss:` と `Pss:`（Proportional Set Size、共有ライブラリ重複計上を除外した実メモリ占有量）を kB 単位で直接取得できる。
- `/proc/<pid>/status`（`PPid:`, `VmRSS:`, `Threads:`）、`/proc/<pid>/fd`（オープン FD 数）、`/proc/<pid>/comm`（プロセス名: `ts5250-desktop`, `WebKitWebProcess`, `WebKitNetworkProcess` 等）を走査してルート PID から全子孫プロセスツリーを漏れなく集計できる。

## 2. 既存ハーネス・合成対向の再利用点
- `scripts/native-lifecycle-linux.py`: 専用 Xvfb (`display_server`)・Node 無し PATH・`DesktopProcess`・`http_json`・`assert_closed`・`run_5250_peer`・`commit_draft` の実装済みパターンを再利用できる。
- `scripts/native-vue-client-smoke.py`: 4 系統（5250・TN3270・VT・5250 SCS プリンター）の合成対向ワイヤ（`peer_5250`, `peer_3270`, `peer_vt`, `peer_printer`）と `send_eor_frame` / `send_printer_record` / `read_eor_frame` が既に実装済みである。

## 3. 進捗台帳の受入条件（`docs/migration/progress.json`）
- `T6.idle-linux`（重み `1/6`）・`T6.active-linux`（重み `1/6`）・`T6.long-run-linux`（重み `1/6`）の共通受入条件:
  - 「現行Rust製品の全関連プロセスを同条件で2回以上測り、条件・運用目標・制約を記録して独立確認する。」
- 計測対象バイナリは `target/debug/ts5250-desktop`（および `account-init` 用 `target/debug/ts5250-server`）。`debug` ビルド・Xvfb・ソフトウェアレンダリング（`LIBGL_ALWAYS_SOFTWARE=1`, `WEBKIT_DISABLE_DMABUF_RENDERER=1`）という条件と、Windows WebView2・GPU 描画・実機長時間運転の未計測範囲を運用ドキュメントへ明記する。
