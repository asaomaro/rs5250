# Requirements: 実機 IBM i (PUB400) DTAQ 送受信・待機・作成・削除検証（T11.dtaq-live-linux / T11.dtaq-live-windows）

## 目的
移行進捗 `T11.dtaq-live-linux` および `T11.dtaq-live-windows`（「DTAQ送受信・待機・作成・削除を実機で完了する」、Linux x86_64 / Windows x86_64）を、ジョブ固有の `QTEMP` ライブラリーのみを用いる安全なネイティブ検証プローブで実機 PUB400（許可済み平文条件）にて検証し受け入れる。

## スコープ
- 対象: 新規 example `crates/hostserver/examples/hostserver_dtaq_live_probe.rs`（`required-features = ["client"]`）と薄い stdlib ランナー `scripts/hostserver-dtaq-live.py`。
- 対象ライブラリーはジョブ固有の `QTEMP` に固定し、共有オブジェクトには一切触れない。
- 既存の `hostserver_program_probe --scenario data_queue` および `test_hostserver_program_live.py`（34 件）は変更・破壊しない。
- スコープ外: TLS（固定対向で既検証）、共有ライブラリー上のデータ待ち行列変更。

## 受け入れ基準（AC）
- [ ] AC1: `hostserver_dtaq_live_probe` が `--self-check`（Node 非依存 PATH、通信なし）で準備検査を通り、実機接続では `QTEMP` 上で作成・属性確認・送信・参照（peek）・受信（receive）・1 秒待機空応答（wait empty）・削除・削除後不在確認・接続閉鎖の 10 工程を固定メタデータのみで報告すること。
- [ ] AC2: Linux x86_64 で `scripts/hostserver-dtaq-live.py` + `hostserver_dtaq_live_probe` により実機 PUB400 平文検証が連続 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`, 10/10 steps）すること。
- [ ] AC3: Windows 11 x86_64 で `C:\Windows\py.exe -3 -I scripts\hostserver-dtaq-live.py` + `hostserver_dtaq_live_probe.exe` により実機 PUB400 平文検証が連続 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`, 10/10 steps）すること。
- [ ] AC4: 秘密・実ホスト識別子・本文を出力・記録せず、`DISPLAY=:98 aidev smoke`（19 本）および `migration-progress.py --check` / `test_migration_progress.py` が通ること。
