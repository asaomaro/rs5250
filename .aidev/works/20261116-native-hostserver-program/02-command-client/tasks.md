# タスク: command clientとservice consumer

## 実装方針

親tasks T2の凍結scopeを5taskへ具体化する。子01のpure値/要求/返信/metadataをそのままproducerとして使い、新しい認証/socketやraw送信公開を作らない。parent design/architectureを継承し、再分割しない。子01は67bd91fで正式test/review済み。高位definition/queue/PCMLとprobeは後続子のscopeである。

## 作業順序と依存関係

下の依存に従い直列に進む。T1の接続移譲とT2のpure ABIは独立だが、rootのCargo/OS/原典/状態管理を競合させないため同時編集しない。各taskの必要試験/独立点検/strict/local commit/clean確認後に次へ進む。承認・tasks/state/commit、原典・実機・両OS・Cargo/fmtはrootが担当する。

## リスク / 留意点

Input(ProgramError)は既存clientの接続を変更しない。Conversation(ClientError)はclosedであり、H1のClosed固定errorへ通信前の入力エラーを流用しない。consumeするopen/closeは失敗時の所有を別に明記する。全public操作は単一absolute deadlineをpreflight/送受信/同期decode/最後のguard復帰まで使い、timeout/cancel/未知conversationはlocal streamを閉じる。再送/再接続/cleanup commandを自動で行わない。

子01 D13/D15に従い属性warningとrawを保持する。Interpretation::Supportedはenvelopeの状態で、RC/接続再利用の保証ではない。実ACS processReturnCodeの接続維持/切断はrootが原典の対応枝を再確認して分類する。短い属性refusal/他fatalの実wire形は未確認を勝手に補完しない。request/replyのProgram Budget、H1の通信量予算とframe prefix capを分け、program16MiBを受信body確保前に適用する。

serviceはQZRUCLSPの7prefixを通常programへ渡す。実ACSのerror領域もreturn領域もOutputであり、error bytesProvidedをinputとして創作しない。API available/errno/host RCを別に保持し、副作用の成否を整数0だけから推測しない。原典表現/vendor source/実識別子/実payloadを追跡しない。新規native APIのみで旧Node/JS値/設定互換や移行処理を追加しない。

## テスト方針

Linux/Windows各pure/client package試験・clippy・workspace型検査、compiled Node無し、数値oracle/境界/異常と意味あるmutationを実施する。通常回帰はloopback peer/fixtureで、Java/ACS/Node/実ホスト無しに再現する。rootはwire/動作の未確定点を一次資料・安全な実機で別に確定し、通常unitの合格へ数えない。optional client無しのpure service codecも独立検証する。

本子の正式test/reviewはこのconsumer sliceのunit/peer契約まで。native businessの安全実機・全consumer/GUI・配布は親統合testに残す。H1のWindows real OS write-stall未確定とcfg(test)注入の区別を維持し、注入をOS由来stall成功へ読み替えない。

## タスク

- [x] T1: 認証で取得したVRMをConnectionへ保持し、redacted getterとcrate内のCommand専用所有移譲を追加する。program受信frame capをH1上限以下へ下げ、正常counter/EndJob raw0・元のcodec/認証/close契約を変えない
      対象: `crates/hostserver/src/client/{bootstrap,connection,error}.rs` `bootstrap::connect`/`Connection`/`FramedConnection`/`frame::receive`/tests — research A2/A3、architecture C10、子01 D12/D15
      依存: なし
      AC: AC1, AC5, AC6
- [x] T2: pure `program::service` でQZRUCLSPのnative plan/結果を実装する。7prefix/Output error8/return4or8/16byte alignment/ReferenceとValue32/VRM別引数制限とnullを先行検査し、通常PreparedRequestとCallReplyへ接続する。API拒否/errno/typed失敗時もrawを保持する
      対象: 新規`crates/hostserver/src/program/service.rs`、既存`program::{names,values,wire}`/tests — research F8..F10/N3/L6、実`RemoteCommandImplRemote::runServiceProgram`/`ServiceProgramCall::run`、architecture C5
      依存: なし
      AC: AC1, AC2, AC3, AC6
- [x] T3: `CommandClient` のopen/metadata/close、ReadyCommandとOperationGuard/OperationError、共通execute、run_command/call_programを実装する。単一既認証socketで属性通常corr1→各通常counterを使い、全preflight/単一期限/同期decode/RC分類/最終復帰まで一つのownerにする。pure入力拒否は既存接続を変更せず、正常host拒否後再利用とfatal/未知/取消時closedをpeerで確認する
      対象: 新規`crates/hostserver/src/client/command.rs`、既存`client::{mod,error,config,connection}`/tests、既存`examples/hostserver_client_probe.rs::phase_name`の対になるformatter、子01`program::wire` — architecture C9/C10/guard、子01 D13..D15、実`RemoteCommandImplRemote::processReturnCode`
      依存: T1
      AC: AC1, AC2, AC3, AC5, AC6
- [x] T4: call_serviceを共通operation/executeへ結線し、API error/戻り/errnoとraw保持の型解釈を同じguard/deadline内で完了する。別socket/認証/暗黙IASP変更/再試行を行わず、service固有の業務成功を推測しない
      対象: `client::command`/`program::service`/tests — architecture C5/C9、research F9/F10/L6、親design service/期限と所有
      依存: T2, T3
      AC: AC1, AC2, AC3, AC5, AC6
- [ ] T5: attrs/command/program/serviceを跨ぐpeer失敗/取消/期限/部分I/O/余分または古いreply/相関枯渇/secret/正常拒否後再利用を回帰化し、consumerの公開手順と後続guard/deadline/受信prefix責務を文書化する。新probe/definition/queue/PCMLを先取りしない
      対象: `crates/hostserver/tests/client_command*.rs`、`client::command` private cfg(test) seamが必要な場合のみ、`docs/reference/native-hostserver-client.md`/`native-program-values.md` — architecture C9とtasks申し送り、子01 test-result未検証の穴
      依存: T4
      AC: AC1, AC2, AC3, AC5, AC6

## 子の着地

全taskのlocal commit後にcross点検と正式test/reviewを実施し、CLI cursorを03へ進める。rootが親tasks T2を同期する。全parent ACと親hostserver T4は、全子の結合検証/正式deliverが済むまで完了にしない。
