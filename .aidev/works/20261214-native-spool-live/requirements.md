# Requirements: 実機 IBM i (PUB400) Spool 本文取得・待ちメッセージ確認・削除検証（T11.spool-live-linux / T11.spool-live-windows）

## 目的
利用者許可（2026-12-14「本人ライブラリーやホームは自由に使って良い」）のもと、移行進捗 `T11.spool-live-linux` および `T11.spool-live-windows`（「spool本文取得・返信・削除を実機で完了する」、Linux x86_64 / Windows x86_64）を、認証ユーザー自身のジョブで専用 `USRDTA('RS5250SP')` を付与して新規生成した検証専用スプール（`QPRTLIBL`）のみを対象に、実機 PUB400（許可済み平文条件）で検証し受け入れる（印刷ライター上の実機 `MSGW` 返信応答は PUB400 に専用ライターが無いため固定対向単体試験で既検証とし、実機では `retrieve_waiting_message` の正常応答と本文取得・SCS 復号・削除・削除後不在確認を検証する）。

## スコープ
- 対象: 新規 example `crates/hostserver/examples/hostserver_spool_live_probe.rs`（`required-features = ["client"]`）と薄い stdlib ランナー `scripts/hostserver-spool-live.py`。
- 操作対象は本実行で `OVRPRTF USRDTA('RS5250SP')` + `DSPLIBL OUTPUT(*PRINT)` により新規生成した本人所有の `QPRTLIBL` スプール 1 件のみに厳密固定し、既存スプールへは一切触れない。
- 既存 `hostserver_program_probe --scenario spool` および `test_hostserver_program_live.py`（34 件）は変更しない。
- スコープ外: 他ユーザー・既存スプールの削除、専用印刷ライターが必要な実機 `MSGW` 返信（固定対向 `client::print::tests::message` で既検証）、TLS（固定対向で既検証）。

## 受け入れ基準（AC）
- [x] AC1: `hostserver_spool_live_probe` が `--self-check`（Node 非依存 PATH、通信なし）で準備検査を通り、実機接続では `command_open`・`spool_created`・`spool_listed`・`command_closed`・`print_open`・`scs_attributes`・`waiting_message_checked`・`eof`・`spool_closed`・`scs_decoded`・`spool_deleted`・`spool_absent`・`print_closed` の 13 工程を固定メタデータのみで報告すること。
- [x] AC2: Linux x86_64 で `scripts/hostserver-spool-live.py` + `hostserver_spool_live_probe` により実機 PUB400 平文検証が連続 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`, 13/13 steps）すること。
- [x] AC3: Windows 11 x86_64 で `C:\Windows\py.exe -3 -I scripts\hostserver-spool-live.py` + `hostserver_spool_live_probe.exe` により実機 PUB400 平文検証が連続 2/2 ラウンド成功（`ok: true`, `exit_code: 0`, `child_stopped: true`, 13/13 steps）すること。
- [x] AC4: 秘密・実ホスト識別子・ジョブ番号・スプール本文を出力・記録せず、厳格 JSON デコードと閉じた失敗分類を満たし、`DISPLAY=:98 aidev smoke`（19 本）および `migration-progress.py --check` / `test_migration_progress.py` が通ること。
