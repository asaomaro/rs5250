# Requirements — `20261212-native-lifecycle-windows`

## 目的
移行進捗台帳（`docs/migration/progress.json`）の Windows x86_64 デスクトップ・ライフサイクル経路（`T5.lifecycle-windows`）について、現行 Rust 製品（`ts5250-desktop.exe`、既存 Vue.js ビルド資産 `ui/dist` を配信）と同一 `--state-dir` 上で、実 5250 接続中の通常終了、二重起動排他、クラッシュ直前保存からの強制終了後再起動・新規 5250 AID 送信、および異常起動（`early-exit` / `missing-assets`）を Node.js なし PATH で 2 ラウンド連続検証し、受入を完了する。

## 対象範囲
- 対象経路: `T5.lifecycle-windows`（重み `1/15`）
- 対象 OS / アーキテクチャ: Windows x86_64 MSVC（`x86_64-pc-windows-msvc`）
- 新規作成・更新対象:
  - `scripts/native-lifecycle-windows.py`（native Windows Python `py -3 -I`、Python 3 標準ライブラリのみ、既定 `--web-root ui/dist`）
  - `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/before-20261212-lifecycle-windows.json`
- 対象外:
  - OS 再起動や電源断レベルのファイルシステム障害
  - 実 IBM i ホスト接続

## 受け入れ基準（AC）

- [ ] AC1: （実 5250 接続中の通常終了）native Windows Python（`py -3 -I`）上の `scripts/native-lifecycle-windows.py` により、Node なし PATH（`C:\Windows\System32;C:\Windows`）および既存 Vue.js 資産（`ui/dist`、`vue-ready` / `vue-ui`）で起動した `ts5250-desktop.exe` から合成 5250 ホストへ接続した状態で通常終了（`CTRL_BREAK_EVENT` → 終了コード 0）し、HTTP 待受け閉鎖およびホスト TCP ソケット EOF を確認すること。
- [ ] AC2: （二重起動排他と 1 台目継続）同一 `--state-dir` で 1 台目の `ts5250-desktop.exe` が 5250 端末接続中に 2 台目を起動した際、2 台目が `settings.lock` 競合により HTTP サーバーを起動せず `status-visible` を表示してクリーン終了でき、その間 1 台目の `/healthz` および接続中 5250 端末が影響を受けず継続動作すること。
- [ ] AC3: （クラッシュ直前保存・強制終了・再起動復元・新規 5250 AID）1 台目で新規システム・セッション設定を保存した直後に 5250 接続中のまま強制終了（`TerminateProcess` / `process.kill()`）し、HTTP 待受け閉鎖とホスト EOF を確認したうえで、同一 `--state-dir` で再起動した `ts5250-desktop.exe` から保存済み設定 2 件が復元され、新規セッションへ接続して `commit_draft`（`AB` / `XY` + Enter `0xF1`）が合成ホストへ到達すること。
- [ ] AC4: （サーバー異常起動の安全な停止・2 ラウンド連続通過）`early-exit`（`window-ready` 直後の終了）および `missing-assets`（存在しない `--web-root` でサーバー未起動のまま `status-visible` 表示→通常終了）を含め、AC1〜AC4 の全フェーズが 2 ラウンド連続で終了コード 0 で通過すること。
- [ ] AC5: （証跡・独立最終レビュー・台帳更新）対象 HEAD・バイナリ SHA-256・検証コマンド・終了結果・未確認範囲を `task-results.md` および `test-result.md` に記録し（秘密・実機本文なし）、独立最終レビュー承認後に前回スナップショットを保存して `docs/migration/progress.json` の `T5.lifecycle-windows` を受入済みへ更新し、`migration-progress.py --write` / `--check` および `test_migration_progress.py` を通過させること。
