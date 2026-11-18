# タスク: Databaseのtransactionと取消

## 実装方針

親のC6/C7で定めた範囲を、transaction設定、資源の事前解放、境界要求と完了証拠、取消の権限、操作epoch、専用制御会話に分解する。既存のSQL requestと応答、台帳、作業と保持の予算、絶対期限を共有する。公開入口の回帰は本子、native実機と公開probeは06と親の統合検証で行う。

## 作業順序と依存関係

transactionの設定と資源寿命を固定してから、境界要求とauto-commit遷移を組み立てる。取消は既存のクライアント所有元と制御会話を検証した上で、未実行と実行中のepoch、操作開始制限、送信後の接続寿命を結線する。各タスクを独立点検、通常検証、strict、秘密走査、ローカルコミットまで済ませて次へ進む。

## リスク / 留意点

- Hostのcommit／rollback応答だけで業務データの復元や、中断後の副作用が無いことを主張しない。設定、境界応答、資源解放、実接続の状態を別に返す。
- 先にresult／locatorを明示解放する。親と実世代の検査を保ち、未確認のstatement再利用、holdやlocator persistence、自動再実行は行わない。
- CancelTicketは同じClient準備元、同peer、Database service、確認済み対象job、実行中の同epochを要する。対象操作と別の認証済み制御会話を一度だけ使い、資格情報・job値・host本文は自動表示しない。
- 取消の制御I/O中に同期lockを保持しない。取消のwriteを試みる瞬間にepochを再照合し、元操作との競合を同じgateで直列に判定する。遅い応答やfuture破棄も対象会話の再利用を許さない。
- F21・F26・F38の実機観測は記録された条件に限定する。F59の結果不明な処理は再実行や別会話からの解放で補完しない。

## テスト方針

合成request/reply、owner付きTCP loopback、同期barrierでの競合、意味変異を用いる。通常試験はLinuxとWindowsネイティブMSVC、Node.js無しの再実行。子の正式テストではworkspaceの既存利用者・起動を確認し、実ホストのtransaction／取消とWindows GUIの未確認範囲を06と親へ引き渡す。

## タスク

- [x] T1: TransactionOptionsとDB会話の確認済み設定を型にする。isolationとauto-commitの独立、既存openの受理境界、未確認設定を成功として使わないことを固定する
      対象: `client/database/{options,mod,exchange}.rs`、`database/attributes.rs::{CommitmentControl,Attribute,ServerAttributesRef}` — 親research F5/F6/F38/A3、design「transactionと取消」
      依存: なし
      AC: AC1, AC5, AC6
- [ ] T2: 境界前のlocator／resultと必要な親資源を、既存cleanupの全件事前検査へ結線する。失効範囲、confirmed free、実世代、未知時の非回収、preparedの再利用根拠を固定する
      対象: `client/database/{cleanup,registry,registry/locators}.rs`、04 D7 — 親research F11/F21/F30/F31/F33/F67、architecture C5/C6
      依存: なし
      AC: AC4, AC5, AC6
- [ ] T3: commit／rollbackを明示hold無しで送る。先行cleanupと同じ絶対期限と予算、送信停止、部分receipt、診断、ackと不明・閉鎖をループバックで確認する
      対象: `client/database/{cleanup,exchange,error}.rs`、`database/request.rs::{StatementRequest::transaction,Transaction}` — 親research F5/F21/F48、architecture C6
      依存: T1, T2
      AC: AC1, AC5, AC6
- [ ] T4: transaction設定変更を検査済みの会話へ結線する。manualからauto-commit trueへ移る際の必要なcommitと属性応答を順に保持し、途中失敗後の再利用不可を固定する
      対象: `client/database/{options,exchange,error}.rs`、`database/attributes.rs::AttributeRequest`、T3の境界処理 — 親research F5/F11/F38/F48、architecture C6
      依存: T1, T2, T3
      AC: AC1, AC5, AC6
- [ ] T5: 既存のClient準備元、認証済みConnectionからDatabaseへのhandoff、機能レベルとjob fieldを用い、制御会話の同一Client／peer／serviceを確認する非公開の権限を結線する
      対象: `client/{mod,connection}.rs`、`client/database/mod.rs::Database::open`、`database/{attributes,request}.rs::{ServerAttributesRef,CancelJob}` — 親research F6/F26/F48/A1/A3、architecture C7
      依存: なし
      AC: AC1, AC5, AC6
- [ ] T6: 一意epochとPendingの一枚ticket、未実行・実行中・確定のguardを実装する。executeとfetchのrun／dropに連動させ、gateがBusy／poisonのとき後続の各DB操作が送信しないことを固定する
      対象: `client/database/{mod,execute,fetch,statement,lob,cleanup}.rs`、`client/connection.rs::FramedConnection` — 親research F6/F26/A1、architecture C7
      依存: T3, T4, T5
      AC: AC1, AC2, AC5, AC6
- [ ] T7: 別の認証済み制御会話で対象jobに取消を送る。control設定から0x1818とlocal closeまでを同じ絶対期限に収め、送信直前のActive再照合と診断、送信開始後のtarget非再利用を結線する
      対象: `client/{connection,database/mod,database/exchange,database/error}.rs`、T5の制御権限とT6のgate、`database/{attributes,request}.rs::StatementRequest::cancel` — 親research F6/F26/F48、architecture C7
      依存: T5, T6
      AC: AC1, AC5, AC6
- [ ] T8: 対象の先着返信、cancelの先着／遅延返信、送信前後の失敗・破棄と部分writeをbarrier付きpeerで反証する。既存業務入口の寿命検査と、06・親へ渡す取消の証拠と未確認範囲を揃える
      対象: `client/database/{execute_tests,fetch_tests,cleanup_tests}.rs`、T6/T7のgateとcontrol peer、`client/connection.rs` の既存loopback補助 — 親research F21/F26/F48、architecture C7
      依存: T3, T4, T6, T7
      AC: AC2, AC5, AC6, AC7
