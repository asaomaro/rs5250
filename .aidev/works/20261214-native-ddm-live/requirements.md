# Requirements: 実機 IBM i (PUB400) DDM メンバー開閉・レコード書込み検証（T11.ddm-live-linux / T11.ddm-live-windows）

## 目的
利用者許可（2026-12-14「本人ライブラリーやホームは自由に使って良い」）のもと、移行進捗 `T11.ddm-live-linux` および `T11.ddm-live-windows`（「DDMメンバー開閉・レコード書込みを実機で完了する」、Linux x86_64 / Windows x86_64）を、認証ユーザー自身のライブラリー（`<USER>1` または `<USER>`）上の検証専用物理ファイル `TS5250DM` に対して実機 PUB400（許可済み平文条件）で検証し受け入れる。

## スコープ
- 対象: 新規 example `crates/hostserver/examples/hostserver_ddm_live_probe.rs`（`required-features = ["client"]`）と薄い stdlib ランナー `scripts/hostserver-ddm-live.py`。
- 操作範囲は認証ユーザー自身のライブラリー配下の `TS5250DM` のみに厳密固定し、毎回作成→DDM 認証→メンバー open→単一書込(`write_one`)→複数一括書込(`write_many`)→メンバー close→DDM close→PF 削除→削除後不在確認まで完結する。
- 既存 `hostserver_program_probe --scenario ddm` および `test_hostserver_program_live.py`（34 件）は変更しない。
- スコープ外: 他ユーザー・共有ライブラリーへの変更、TLS（固定対向で既検証）。

## 受け入れ基準（AC）
- [x] AC1: `hostserver_ddm_live_probe` が `--self-check`（Node 非依存 PATH、通信なし）で準備検査を通り、実機接続では `command_open`・`own_library`・`pf_created`・`ddm_authenticated`・`member_opened`・`write_one`・`write_many`・`member_closed`・`ddm_closed`・`pf_deleted`・`pf_absent`・`command_closed` の 12 工程を固定メタデータのみで報告すること。
- [x] AC2: Linux x86_64 で `scripts/hostserver-ddm-live.py` + `hostserver_ddm_live_probe` により実機 PUB400 平文検証が連続 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`, 12/12 steps）すること。
- [x] AC3: Windows 11 x86_64 で `C:\Windows\py.exe -3 -I scripts\hostserver-ddm-live.py` + `hostserver_ddm_live_probe.exe` により実機 PUB400 平文検証が連続 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`, 12/12 steps）すること。
- [x] AC4: 秘密・実ホスト識別子・ライブラリー名・レコード本文を出力・記録せず、厳格 JSON デコードと閉じた失敗分類を満たし、`DISPLAY=:98 aidev smoke`（19 本）および `migration-progress.py --check` / `test_migration_progress.py` が通ること。
