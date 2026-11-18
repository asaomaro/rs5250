# タスク: native Database statement client

## 実装方針

親T3の凍結scopeを分解する。coding中に開始/run境界の予算所有をT9へ切り出した（D29）。親sliceや既存T6〜T8のIDは変えない。02のpure codecを所有元から利用し、認証済みDatabase接続の消費、資源台帳、属性、prepare/execute/fetch/複数結果/cleanupを結線する。03内では再splitしない。LOB能力/逐次文字変換は04、transaction/取消の公開操作は05、probe/live/公開手順は06と親統合に残す。旧API互換・設定移行・SQL推測を追加しない。

## 作業順序と依存関係

下の`依存:`に従う。返信の複数typed consumerが同じphysical/logical backingを保持できる境界を先に固定し、接続identity/台帳を経てnetworkへ結線する。実装は直列。各taskのLinux/Windows通常検証・独立taskcheck・strict・明示stage・秘密scan・local commit/cleanの完了後に次へ進む。最後にcrossと子正式test/reviewを通す。

## リスク / 留意点

- rootは原典/実機/OS/Cargo/fmt/変異/秘密scan/state/tasks/commitを専管し、実装と内部点検だけ委譲する。author編集・reviewer点検・Cargoの間にsource mutationを挟まない
- typed診断/属性/metadata/row/LOBがenvelopeを個別consumeする現状を、body copyやRLE再parse無しで合成する。共有control/index/containerとactual capacityを課金し、別ledgerや狭いcurrent capを迂回させない。公開Cloneを安易に付けない
- socket take後の失敗/dropはfinishせずclose。受信全CP/終端の検証前にReadyへ戻さず、既知SQL意味拒否と未知拒否、Delivery/業務完了/cleanupを分ける。SQLの再実行・drain・接続fallbackは無い
- operation期限は全往復で同じprivate Deadlineを使用する。入力値/descriptor/requestの全count・budget・encodeはexchange lease前に完了し、相関patchはallocation無し
- tokenは非Clone/非Serialize・private constructor、Database identity/checked世代/slot/親を検査する。dropによる暗黙cleanupや削除ack前のwire ID再利用はしない。Registryは04/05が追加できるowner境界を保つ
- LOBが判明した時点のUnsupportedは一時境界として記録し、row LOCをscalar化/架空token化しない。output marker LOCは親designの継続Unsupported境界と部分結果/Closedを守る
- Phase変更はprogram probe/harness等の対資産も同期する。loopback/pure合格をnative SQL実機・Windows GUI・親全体完了へ読み替えない

## テスト方針

独立合成bytesとowned loopbackを通常回帰とする。Java/ACS/Node/実機に依存しない。Linux/Windowsでhostserver default/client、必要example build/compiled Node無し、Clippy/fmtをtask影響に合わせて確認する。共有retentionのowner生存とcurrent cap、wrong service/context/owner/世代/ID上限、属性拒否、全CP検査、EOF同梱最終行、複数結果/marker、期限共有、partial write/drop/peer EOF、cleanup未知と再利用禁止を反証する。

rootの意味変異はsource固定時に一件ずつ実行・復元し、runtime失敗を確認する。子末尾の正式testは同一最終snapshotのworkspace行列/起動を確認するが、Source/nativeの安全2freshとWindows GUIを含む結合検証の責務は親に残す。

## タスク

`AC:`の参照元は親`../requirements.md`の「完了条件（受け入れ基準）」AC1〜AC7。本文は複製せず、各taskの入力/対象は下記アンカーと親research/architectureで辿る。

- [x] T1: 同じ検証済み返信をtyped診断/属性/metadata/row/LOBへ合成できる共有所有境界を実装する。physical/logical bodyをコピーせずRLE再展開せず、索引/control/typed ownerの保持とcurrent cap/workを検査する
      対象: `database/wire.rs::ReplyEnvelope`、`database/{diagnostic,attributes,format,row,lob}.rs`のparse/owner、`database/cell.rs::RawRegion`、既存`tests/database_{wire,diagnostic,format,row,lob,rle}.rs`と新規共有返信契約試験 — 親architecture C2/C3/C4、02 walkthroughのconsumer申し送り/decisions D65
      依存: なし
      AC: AC1, AC2, AC3, AC6
- [x] T2: credentialsを保持しないPreparedContext identityとDatabase専用consume handoff、検証済みoptions/公開Deadlineを追加する。別prepare/誤service/無効capを拒否し、既存Command接続の契約を保つ
      対象: `client/mod.rs::Client::prepare_with`、`client/bootstrap.rs::connect`、`client/connection.rs::Connection::{new,into_command_parts}`、`client/config.rs::Deadline`、新規`client/database/{mod,options}.rs`、`client/error.rs`と`examples/support/mod.rs`/`scripts/hostserver_program/contract.py` — 親research A1/A2/A3/A10/F1/F7/F38、architecture C5
      依存: T1
      AC: AC1, AC2, AC5, AC6
- [x] T3: Database固有の有界Registryとstatement/execution/result tokenを実装する。親子関係/remote state/世代/台帳lease、RPB/descriptorの1..9998割当てとack前非再利用を固定し、04/05が能力を追加できる所有境界を作る
      対象: 新規`client/database/registry.rs`、`client/database/{mod,statement,result}.rs`のtoken、`database/limits.rs::{RetainedLedger,RetentionLease,ExecutionWork}` — 親design client入口とtoken/architecture C5/C6、research F9/F30/F31/F33/F37
      依存: T2
      AC: AC1, AC2, AC5, AC6
- [x] T4: Database openと共通の事前encode/exchange/reply検査・意味error契約を結線する。set/retrieve attrs、ISO/precision63/extended/明示true-auto mode2、完全返信後finish、全往復期限・保持/workを適用し、未知失敗は閉鎖する
      対象: 新規`client/database/{mod,options,error,exchange}.rs`、`client/connection.rs::{FramedConnection,Exchange}`、`database/{attributes,wire,diagnostic,limits}.rs` — 親research A2/A3/F7/F8/F18/F27/F32/F37/F38、architecture C3/C5/C6
      依存: T1, T2, T3
      AC: AC1, AC2, AC5, AC6
- [x] T5: prepareのRPB create ack→1803/marker describe→必要descriptor変更とmetadata所有を結線する。Set/Connection/誤owner/上限を送信前拒否し、複数往復途中失敗のlocal/remote状態を区別する
      対象: 新規`client/database/statement.rs`、T3 Registry/T4 exchange、`database/{request,format,binding}.rs` — 親research A8/A9/F9/F19/F32/F37/F53、architecture C6
      依存: T4
      AC: AC1, AC2, AC3, AC5, AC6
- [x] T6: native bindingsの事前検査/encodeとQuery open・Change execute・Call scalar output、Executionの結果数/件数/診断を結線する。input LOCは04待ちの明示Unsupported、output marker LOCは親designの事前/事後境界を守る
      対象: `client/database/{mod,statement,result,execute,error,exchange,registry}.rs`、`database/{binding,request,diagnostic,row}.rs`、`tests/database_request.rs`と同ownerの通常試験 — 親research F13/F18/F19/F27/F32/F56〜F59/F65、architecture C6、design pure値・結果、子D33
      依存: T5, T9
      AC: AC1, AC2, AC3, AC5, AC6
- [x] T7: 有界fetch/FetchBatch/More・End・CursorClosedとnext_resultを結線する。EOF返信の最終行/NULL/mapping/unsupportedを保持し、結果close前の遷移/申告数不整合/返却batch保持中の予算超過を拒否する
      対象: `client/database/{result,fetch,fetch_tests,execute,error,exchange,mod,registry}.rs`、`database/{request,row,format,diagnostic,limits}.rs`、`tests/database_request.rs` — 親research F10/F18/F19/F27/F31/F37/F54/F55/F66、architecture C4/C6、子D34
      依存: T6
      AC: AC1, AC2, AC3, AC5, AC6
- [x] T8: close_result/close_statement/close_all/closeと失敗後再利用禁止を結線する。子資源→descriptor/RPBを順序付きで明示ackし、cleanup失敗/Unknown/部分結果を分離、token失効とID解放を検査する。04/05への未結線/未確認を記録する
      対象: `client/database/{mod,registry,cleanup,cleanup_tests,error,statement,result}.rs`と既存のloopback fixture、`database/request.rs`、`tests/database_request.rs` — 親research A2/F18/F19/F30/F31/F33/F37/F67、architecture C5/C6、design予算・秘密と異常系、子D35
      依存: T7
      AC: AC1, AC2, AC3, AC5, AC6

- [x] T9: start/runをまたぐ単一operation budgetと、未送信Reservedだけを回収するprivate Pending基盤を実装する。actual ExecutionWorkとoperation stateを一体所有し、短い再借用でもused/frames/初期costをresetしない。回収世代と定数cleanup費用はbind前にchecked/admitし、any-wire-attempt後は回収しない
      対象: `database/limits.rs::{ExecutionWork,OperationWork,bounded_add}`、`client/database/registry.rs::{CounterLease,RegistryOperation,ExecutionCounters,Resources::reserve_execution}`と同ownerの通常unit — 親architecture C5/C6/C7、子D29。新private owned-operation/ReservedExecutionGuardはここで定義し、公開Pending/start_execute/ネットワーク結線はT6へ残す
      依存: T5
      AC: AC1, AC2, AC5, AC6

- [x] T10: 正式review R1で見つかった属性交換の診断保持漏れを修正する。後段の予算・期限・finish失敗でも解析済み診断をFailureに保持し、ReplyReceivedと接続閉鎖を確認する
      対象: `client/database/exchange.rs::attribute_exchange`、`client/database/open_tests.rs` — 正式review R1、D36
      依存: T4
      AC: AC2, AC6
