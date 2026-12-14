# Requirements: 実機 IBM i (PUB400) IFS 一覧・読書き・変更・閉鎖検証（T11.ifs-live-linux / T11.ifs-live-windows）

## 目的
利用者許可（2026-12-14「本人ライブラリーやホームは自由に使って良い」）のもと、移行進捗 `T11.ifs-live-linux` および `T11.ifs-live-windows`（「IFS一覧・読書き・変更・閉鎖を実機で完了する」、Linux x86_64 / Windows x86_64）を、認証ユーザー自身のホーム配下（`/home/<profile>/ts5250_ifs_live`）のみで完結する native probe により実機 PUB400（許可済み平文条件）で検証し受け入れる。

## スコープ
- 対象: 新規 example `crates/hostserver/examples/hostserver_ifs_live_probe.rs`（`required-features = ["client"]`）と薄い stdlib ランナー `scripts/hostserver-ifs-live.py`。
- 操作範囲は `/home/<profile>/ts5250_ifs_live` 配下のみに厳密固定し、末尾でファイル・ディレクトリを削除して不在確認まで完了する。
- 既存 `hostserver_program_probe --scenario ifs` および `test_hostserver_program_live.py`（34 件）は変更しない。
- スコープ外: 他ユーザー領域・システム領域への変更、TLS（固定対向で既検証）。

## 受け入れ基準（AC）
- [x] AC1: `hostserver_ifs_live_probe` が `--self-check`（Node 非依存 PATH、通信なし）で準備検査を通り、実機接続では `file_open`・`home_stat`・`mkdir`・`write_file`・`list_dir`・`read_file`・`update_file`・`rename_file`・`read_renamed`・`delete_file`・`rmdir`・`file_closed` の 12 工程を固定メタデータのみで報告すること。
- [x] AC2: Linux x86_64 で `scripts/hostserver-ifs-live.py` + `hostserver_ifs_live_probe` により実機 PUB400 平文検証が連続 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`, 12/12 steps）すること。
- [x] AC3: Windows 11 x86_64 で `C:\Windows\py.exe -3 -I scripts\hostserver-ifs-live.py` + `hostserver_ifs_live_probe.exe` により実機 PUB400 平文検証が連続 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`, 12/12 steps）すること。
- [x] AC4: 秘密・実ホスト識別子・ファイル本文を出力・記録せず、厳格 JSON デコードと閉じた失敗分類を満たし、`DISPLAY=:98 aidev smoke`（19 本）および `migration-progress.py --check` / `test_migration_progress.py` が通ること。
