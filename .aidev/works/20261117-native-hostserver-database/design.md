# 仕様: native Database consumer

## 概要

認証済みDatabase接続を、新規RustのDatabase ownerへ一度だけ引き渡す。pureなSQL要求/返信・metadata/値のcodecと、任意client featureの会話/資源操作を分ける。statement/marker/execute、複数結果と行/診断、入力LOBと出力LOB、transaction/取消を明示したAPIで使える状態にする。UI/HTTP/MCP/configと業務のinsert/upload編成は後続T6の責務であり本workから呼ばない。

## 設計方針

D17/D18の接続owner＋資源台帳を採用する。Database以外にsocketとremote handleの所有を分けず、callerは封印された非Clone tokenを渡す。全通常操作は`&mut Database`で直列、取消だけは専用control接続で並行する。pure defaultにはtokio/TLS/DNS/Java/Python/Nodeを追加しない。legacy API・設定・JS値の再現と初回変換は無い。

## 対象範囲

- 新設pure: `crates/hostserver/src/database/{mod,error,limits,wire,attributes,format,row,value,diagnostic,rle,lob}.rs`
- 真の共有数値owner: `crates/hostserver/src/numeric.rs`。既存`program/values.rs`等のDecimal利用側を直接参照へ更新し、Programから再輸出しない
- 新設client: `crates/hostserver/src/client/database/{mod,statement,result,lob,transaction,cancel}.rs`
- 既存接続基盤: `client/{mod,bootstrap,connection,error}.rs`のprivate Database handoff/準備context identity/SQL phase。public raw I/Oは追加しない
- `crates/ebcdic/src/strict.rs`と新設`strict_stream.rs`: 同じ変換表/strict規則を使う有界逐次decoder。必要なpublic入口を`ebcdic`所有元に置く
- 通常合成/owned loopback回帰、`hostserver_database_probe` exampleとstdlibのlive harness/契約試験、Linux/Windows検証手順、`docs/reference/native-hostserver-database.md`、対になるphase/probe語彙と起動事前build設定
- 本workのdesign/architecture/tasks/test/reviewと外側台帳。移行元/ACS成果物を追跡しない

## 依拠する既存の事実

- E1: `Connection::into_command_parts`はCommand専用消費handoff、`FramedConnection::{begin_exchange,lower_frame_limit}`と`Exchange::{next_frame,finish}`はsocketのtake/返却を所有する（`crates/hostserver/src/client/connection.rs`、research F1/F7/F16/A1〜A3）。Database consumerの既存実装は無い（lib/client/program探索F1）
- E2: `client/frame.rs::{send,receive,Budget}`はwrite開始後PossiblySent、server/correlation検査、1exchange64frame/32MiBを持つ。これは全SQL寿命/返却値保持量の予算ではない
- E3: `StrictCodec`は全値count→emit、部分codec状態を持たない（`crates/ebcdic/src/strict.rs`、F16/F28）。`SecretBytes`はzeroizing Vecのowner（`crates/hostserver/src/secret.rs`）
- E4: `program/values.rs::{Decimal,ValueType,Value}`と`program/limits.rs`は現在Program所属。Decimalのsign/digits/scaleとpacked/zonedの手順だけを共有核へ移せる。SQLのscaled整数/NULL/日時等の既存ownerは無い（F16/F29/F36）
- E5: ACS actual class/methodの索引はresearch F2〜F37/A8/A9。request40byte/LL-CP、SQLCA、format/row/marker、attrs、LOB/transaction/cancelの数値根拠は同文書に閉じ、一次物はrootがscratchで直読した。型/圧縮の全class読了や全版保証はしない
- E6: Source2fresh/read-only/direct/typed/LOB/診断/一時表/取消のreceiptはresearch回答表。native SQLは未実装。Sourceで一時表rollback後に行が残り、CL delayは取消returnでも中断しなかった（F21/F26）。設計は未確認の実効果へ依拠しない
- E7: `examples/support/mod.rs::{phase_name,maximum_failure}`と`scripts/hostserver_program/contract.py`の閉じた語彙、語彙sync回帰はcommon Phase変更の対資産（A10）。既存ClientErrorはすべてClosed（client/error.rs）なのでSQL意味エラーをそこへ統合しない

## インターフェース / データ構造

以下は新規API契約。責務/所有と状態を固定し、細かな引数builderの配置はarchitectureで確定する。

### pure値・結果

- `DatabaseLimits`は検証済みimmutable上限。`DatabaseError`は閉じたkind/位置単位だけを暗黙表示し、SQL/列名/値/raw/診断をcauseへ入れない
- `StatementKind::{Query,Change,Call,Set,Connection}`をcallerが明示。Sourceのnative typeは順に2/1/3/0/6（F32）。本workの実行対応はQuery/Change/Callのみ。Set/Connectionはprepare以前にUnsupported/NotSentとして拒否し、設定はtyped transaction/属性APIだけから行う。SQL tokenizer/書換え・kind推測は無く、callerはSQLに合うkindを指定する責務を持つ。prepare後の実metadata/result countを検査し、kindを結果数の保証にしない
- `SqlText`はzeroizing UTF8 owner。`ColumnDescriptor`は型/nullable/CCSID/幅/precision/scaleを保持し、名前/label等の外部文字はsecret ownerへ分離する。名称はexplicit borrowのみ
- `SqlValue`: NULL、signed整数のunscaled+scale、F32/F64のraw bits、共有`numeric::Decimal`、Boolean、Text、Binary、Date/Time/Timestamp、inline LOB。数値/日時もredacted表示・非Serialize/非Clone、owned入力はreject時も消去する
- `SqlCell::{Value,Null,MappingError,Unsupported}`。MappingErrorはindicator -2/列位置と有界rawを保持し、NULL(-1)と同一視しない。Unsupportedは有界rawとdescriptorを明示borrowでき、typed成功にしない。入力では未知型/CCSID/不正値を送信前拒否する
- LOCはscalar値へ押し込まず、clientの`ResultCell::{Scalar(SqlCell),Lob(OutputLobToken)}`で取得する。pure row parserのcrate-private`DecodedCell::Locator`は検証済みhandle/descriptorをclient台帳へ渡し、台帳登録と保持課金の成功後だけOutputLobTokenを作る。locatorを一般のBinary/整数へ変換しない。public pureのraw row借用は会話操作能力を持たない
- `Bindings`は方向付き`Binding::{Scalar(SqlValue),InputLob(&InputLobToken),Default,Unassigned,Output}`の有界列。InputLobは同Database/statement/marker slot/世代/型の一致をexecute前に検査し、output tokenを入力へ使えない。InputOutput markerは対応descriptorと入力値に加えて出力slotを予約する。`create_input_lob`がInputLobTokenを返し、実executeの行resultのResultCellがOutputLobTokenを返す。read/freeは両tokenを区別したborrowを受け、write/truncateはInputLobTokenだけを受ける
- `SqlDiagnostic`はhost class/u32 bit patternからのsigned RC、SQLCode/SQLSTATE、ERRD等を別保持。SQLSTATE・本文・各名称も暗黙表示しない。SQLCA列/警告/未知CPは順序付き・有界で保持し、重複を黙って最後だけへしない
- `Execution`は`Results { advertised, current }` / `Update { count: Known|Unknown }` / `NoResult`を持ち、警告/診断は独立。`FetchBatch`はrowsと`More|End|CursorClosed`を併記し、EOF返信内の最終行を失わない。`next_result`は前resultの明示close成功後に進み、申告countと取得済みcountを検査する。出力markerは方向付きdescriptorとscalar値を別に返し、変換不能をundefinedへしない。出力markerにlocator型を申告された場合は本workではUnsupportedで、row result所有のOutputLobTokenを作らない。execute前のdescribeで判明した場合は送信前拒否、実行返信で初めて判明した場合は取得済みscalar/診断と部分結果を保持してClosed/remote資源Unknownを返す。statement所有と推測したLOC操作/cleanupは送らない
- 操作結果には`request_delivery`、`business_completion`、`conversation_state`、`cleanup`を分離する。SQLの既知拒否/警告は完全frameを検査した場合に限りReadyを保持可能。SQL/hostエラーの全てを再利用可にはしない

### client入口とtoken

```rust
Database::open(connection: Connection, options: DatabaseOptions, deadline: Deadline)
Database::prepare(&mut self, sql: SqlText, kind: StatementKind, deadline: Deadline)
Database::start_execute(&mut self, stmt: &StatementToken, bindings: Bindings)
Database::start_fetch(&mut self, result: &ResultToken, rows: NonZeroU32)
PendingOperation::cancel_ticket(&mut self) -> Result<CancelTicket>
PendingFetch::cancel_ticket(&mut self) -> Result<CancelTicket>
PendingOperation::run(self, deadline: Deadline) // async
Database::next_result(&mut self, execution: &ExecutionToken, deadline: Deadline)
Database::{close_result,close_statement,free_lob,close_all,close}(..., deadline)
Database::{set_transaction,commit,rollback}(..., deadline)
Database::{create_input_lob,read_lob_chunk,write_lob_chunk,truncate_lob}(..., deadline)
CancelTicket::request(self, control: Connection, deadline: Deadline) // async
```

`Connection::into_database_parts`はcrate-private、Database以外を拒否/消費し、E1同様にcapを下げる。認証meta/peer/context/close期限を渡す。open失敗は会話を返さない。tokenのconstructor/数値ID/Clone/Serializeは公開しない。tokenはDatabase固有identity＋checked世代＋slotの局所指定だけを持ち、他会話/close済み/古世代を送信前拒否する。locator自体は台帳内だけ。

台帳はstatement/result/入力LOB/出力LOBの親子関係とremote stateを所有する。tokenを失っても台帳が残り、close_allで回収可能、上限は自然回収まで解放しない。slot再利用は世代を増加し、世代/相関/IDが尽きたらwrapせず新操作を拒否して会話を閉じる。RPB/descriptorのwire IDはSource通常範囲1..9998内で有界に割当て、削除ack以前に使い回さない（F9）。

### 型の対応matrix

| 型/形式 | 対応契約 |
|---|---|
| signed16/32/64、FLOAT32/64、packed/zoned decimal | width厳密、整数scale保持、63桁/scale63以内、負zero/NaN bits保持、暗黙丸め無し |
| CHAR/VARCHAR/LONG VARCHAR、GRAPHIC/VARGRAPHIC/LONG VARGRAPHIC | StrictCodec対応CCSIDのみ、prefix bytes/2byte unitsをmetadataで分ける。固定paddingを削除しない。入力paddingは型の規則で明示 |
| BINARY/VARBINARY、Boolean | bytes厳密、variable prefix2、BooleanはF0/F1だけ正常。その他はInvalidValue |
| DATE/TIME/TIMESTAMP | ISO文字wire、year0001..9999、hour24:00:00保持、timestamp fraction0..12を桁数ごと保持。timezone推測無し |
| inline BLOB/CLOB/DBCLOB / locator960/964/968 | inline prefix4、row出力LOCとmarker入力LOCの能力/寿命は後節。出力marker LOCは明示Unsupported。宣言最大長を全量allocationサイズにしない |
| DECFLOAT/ROWID/XML/ARRAY/未知型・未知CCSID | 入力Unsupported、出力descriptor＋bounded rawのUnsupported。SQL成功とtyped decode成功を分ける |
| original/extended/super scalar format、original/extended row | 境界とfield offsetsを完全検査して対応。超過/重複不正/未知critical形はdecode拒否 |
| package SQLDA、variable/array row、stream-fetch、old/VLF圧縮、dynamic package | 本workのconsumerでは明示Unsupported。F28のSQLDAを通常replyへ誤適用しない |
| plain / RLE | 応答はplain/RLEを検査。要求はplainを標準、明示RLE policy時だけF4の閾値。RLEは実展開長一致/予算を必須にする |

未対応descriptorでもraw row spanを構造的に分割できる場合だけUnsupported cellとして返す。幅/offset自体が未検査なら安全に分割できず、reply取得済みのDecodeFailureとして会話を閉じる。NULL/mapping errorはunknown typeより先にindicatorを判定するが、raw span検査は省略しない。

## 振る舞いの詳細

### 属性・statement・結果の状態

openはset/retrieve attributes(1f80/1f81)と返信能力を検査し、送信CCSID/ISO date/time/precision63/extended format、autocommitとisolationを明示設定する。RDBはcaller明示時のみ。既定はauto-commit有効、Sourceのtrue-auto support mode2を要求し、未対応/拒否ならopenを明示失敗とする。Source既定mode1への自動fallbackは無い。native実機がmode2を確認するまでは対応確認済みと書かない（F32）。library listを推測/設定しない。

prepareはRPB createの明示ack後、1803でstatement/marker metadataを取得する（F37）。bindingsはdescriptor方向/実数/NULL/default/unassignedを区別して全検査する。入力値と全requestをcount→budget→encodeし終えてからexchangeをleaseする。相関patchは確保無し。prepare/execute/read/closeは単一操作deadlineを全往復で共有する。

Queryは1804でopen、180bの明示有界fetchを使いprefetch/streamを無効にする。Changeは1805、Callは結果数/出力marker/next_resultを処理する。hostの複数row/frameと複数resultは別に数える。通常要求は確認した単一2800返信を完了単位にし、受信したCP群のrow/format/SQLCAを全走査してからfinishする。非対応stream continuation/未解釈の終端はfinishせず閉じる。追加診断が必要なら同じRPBで1f00を発行するがSQLは再実行しない（F32/F37）。

```mermaid
stateDiagram-v2
    [*] --> Opening
    Opening --> Ready: attrs acknowledged
    Ready --> Pending: request prevalidated
    Pending --> Ready: cancelled before run / no send
    Pending --> InFlight: run leases socket
    InFlight --> Ready: complete validated reply
    InFlight --> Unusable: timeout / malformed / dropped future
    Ready --> Unusable: resource or cancel state uncertain
    Unusable --> Closed: local socket dropped
    Ready --> Closed: explicit close / owner drop
```

Unusableは新しい業務要求を一切送れない状態。socketをまだin-flight leaseが所有する場合は、そのfuture終了/drop時に物理closeする。atomic flagだけで直ちにsocketを閉じたとは主張しない。

### LOB能力・分割と寿命

- 入力locatorはstatement/marker descriptorに所有され、result closeでは失効しない。出力locatorはresultに所有され、next row/EOFだけで失効させない（F30/F31/F33）。同じhandleのtokenを別のresultへ転用しない
- 入力生成はmarker describe/initの確認済みreplyから取得し、書込みは1817、読取り/長さ1816、明示free1819。出力locatorはread/freeだけ。output writeはUnsupportedとして送信前拒否（F24）
- offset/sizeは明示unit付き`LobPosition::{Bytes,GraphicUnits}`。DBCLOBは2byte unitsとhost bytesをchecked変換、>i32::MAXをclampしない。CLOBのCCSID/byte countとUnicode scalar/UTF16 unitsを混同しない。返信LOB先頭の未解釈2byteをCCSIDへ推測しない（F20）
- `read_lob_chunk`はmax_chunk_bytes以内のSecretBytesと実長/終端、unit位置を返す。短readだけでEOFとせずcurrent length/要求位置/実量を照合する。順次raw chunkを任意にtyped Textへ変換しない。TextReaderは同codecの逐次decoderを持ち、UTF8/UTF16 surrogate/DBCS shift・奇数pairを最大有界carryへ保持し、EOFで不完全文字を拒否する
- 入力writeはBinary、SBCS CLOB、UTF16 DBCLOBの境界整合chunkを対応する。mixed/UTF8 CLOBの任意位置writeは本workではUnsupported。strict count/encode済みchunkだけ送り、全体を先に読まない。appendはcallerがcurrent lengthを明示取得しunit一致を検査、同Database操作の間に別writerを入れない
- write/truncateはack＋取得した長さを返す。送信後失敗は適用範囲不明として会話と当該資源を再利用禁止、再送/補完しない。setClobが全量を暗黙materializeするSource経路はAPIに持たない（F17）
- close_resultはそのresultのLOCをlocal失効し、host cursor closeと必要freeの結果を別記。close_statementは子result/input/descriptor/RPBを順序付きで閉じる。hostが既に失効させたLOCの負RCはKnownGone候補として実操作/親状態により分類し、未測定の全負RCを成功へしない（F30）。cleanup失敗は主結果と独立のreceipt、remoteunknownを明示して会話を閉じる
- transaction境界はremoteの全寿命を測れていない。commit/rollback/set_transaction後に全result/LOB tokenを保守的にlocal失効し、callerへ`InvalidatedByTransaction`とcleanup状況を返す。台帳から消して成功扱いにはせず、不明資源は会話closeへ進む。statementの再利用可否はknown ack/descriptor状態で決める。hold cursor/persist locatorを提供しない

### transactionと取消

`TransactionOptions { auto_commit, isolation }`はenum、isolationはNone/ReadUncommitted/ReadCommitted/RepeatableRead/Serializableをwireの事実へ対応する。CHG/CS番号をJDBC enumからコピーしない（F6）。active manualからautocommit trueへは先にcommit ack、その後attr ack。部分成功はcommit完了/attr未完了と区別してClosedにする。commit1807/rollback1808はhold無しを明示し、成功はhost要求ackである。logged表のrow復元を保証済みと書かない。一時表のF21実測は件数/ackだけの条件付き基準。

操作開始の同期`start_execute/start_fetch`は台帳/入力/予算とoperation epochを確保し`PendingOperation`を返す。ticketは同epochにつき一つだけ発行、operationを複製しない。Pendingをrun前dropした場合は未送信でReady、runをpollしてsocketをtakeした後のdrop/timeoutは既存Exchangeのclose契約。早期parse失敗もfinishしない。

CancelTicketは内部Arc gateとsecret job IDを共有し、資格情報を持たない。callerが別途認証済みのDatabase controlを一度だけ消費してrequestする。同Client::prepare由来のprivate Arc identity、targetと同peer、Database serviceを検査し、未一致なら送信しない。同Clientのconnectは従来のTLS/認証/期限検証を毎回行い、identityはそれを省略する権限ではない。Client::prepareを再実行した別contextは同host文字でも拒否する。

- gate内の状態はPending/Active/Settled、cancel leaseはNone/InProgress/Done、poisonフラグ。run前のcancelはNotActive、settled/古epochはStale、cancelの再使用はAlreadyRequested
- Activeだけを同じgate lock内で確認してleaseを取る。active requestが完了してもlease中は次業務requestをBusyとして送信前拒否する。control I/O中にlockを持たない
- controlはset attributes/cancel1818に対象job IDを使い、各段階のDeliveryを保持。cancel write開始前の失敗はNotSent、leaseを解放して対象futureの実際の結果に従う。cancel write開始後のtimeout/拒否/未来dropで効果不明ならpoisonを立て次操作を禁止する。RAII leaseはdrop時も同規則
- cancel ack成功も`CancelRequested`だけであり`Interrupted`ではない。元requestの完了/SQL診断と別に観測する。leaseがある間にtarget replyが先着した場合は、そのreplyを保持しても次operationは待つ。ack後に遅れて取消が効く可能性を消すため、**cancel writeを試みたtargetはack有無にかかわらず当該operation完了後に閉じ、次業務requestを許可しない**。自動drain/再接続/再実行は無い
- operation完了とlease取得のraceはgateの同じlockで直列に判定し、settledならcontrolを送らない。制御接続は要求終了/失敗でlocal closeし、他queryを実行しない

## 予算・秘密と異常系

既定cap（callerは下げられる。上げる場合もchecked absolute cap内）: frame1MiB、logical expanded1MiB、SQL UTF8とhost text各256KiB、columns/markers各1024、statement32、result64、locator256、chunk64KiB、単一値/row1MiB、保持総量16MiB、1operationの送受信/変換/展開work32MiB/frames64、1execution rows100000/results64/work64MiB、1会話work256MiB。上限構造/非zero/相互関係を接続前に検査。logicalCP/metadata fields/diagnostic件数は各1024/1024/64。全allocationには実capacityとcontainer要素領域をchecked課金し、入力Vec/Stringの過大capacityも受理前課金する。

保持量は共有retained ledgerへのleaseで課金し、row/raw/typed/diagnostic/token/container/decoder carryのownerが最後にdropするまで戻さない。callerがbatchを保持したまま次fetchしても上限が効く。累積workは解放で戻さず、count/emit両pass・raw→typed・圧縮前後・空返信反復も課金する。OS/TLS/allocator内部、callerが明示borrow後にcopyした値、全stack/register copyの消去、OOMからの完全回復は保証しない。

preflight InvalidInput/Unsupported/LimitはNotSentでReadyを保持できる。framing/identity/correlation/宣言長/未知critical shape違反、受信後に保持/作業量を超えた場合、通信失敗はClientErrorと同じClosed。SQL意味エラーは`DatabaseFailure { diagnostics, delivery, completion, state, cleanup }`として分け、診断本文はexplicit borrowのみ。Known SQL拒否で会話を保持できても、部分業務副作用の不在は推定しない。主処理成功＋cleanup失敗を全体成功へ平坦化しない。

RLEはcompressed入力/declared output/実出力を各capで検査し、count×pair/offset/lengthのchecked演算、宣言長への完全一致、未知tail/途中escape/過剰expandを拒否する。Sourceの未生成tailをzeroで埋める挙動は再現しない（F35）。不正Boolean、prefix/CCSID/日時/decimalの不正を空文字/NULL/丸めで吸収しない。

## 検証と後続workflow

通常検証は独立の合成byte列/期待値とowned TCP loopbackで行い、actualACS/host/Javaは要さない。supported scalar matrix、metadata非ゼロorigin/重複/overflow、EOF＋row、mapping＋warnings、複数result/output marker、cleanup負RC、input/output寿命、deadline/partial write/drop、cancel stale/race/lateackとpeerEOF、予算保持中の次fetch拒否を両OSで検査する。値やSQLの暗黙表示/Serialize/Clone、layer方向はコンパイル失敗/走査等で確認する。安全な意味変異（NULLとmappingの統合、EOF行破棄、世代照合欠落、取消poison欠落、capacity課金欠落）をrootが一つずつ当て、関連回帰が失敗してから完全復元する。

root専管のliveは既存秘密provider/`.env.verify`/同OStrusted child管理を使う新SQL probe/harnessで、read-only定数、prepared-marker再利用、typed edges、output LOB read/寿命、input Binary/SBCS LOB write/長さ/寿命をSourceとnativeそれぞれ2fresh検証する。transactionはDECLARE成功後の同job QTEMP専有表だけでack/count/drop/不存在を観測し、logged rollback保証へしない。取消は有界own-job delayを必要時再確認し、早期中断しなくても実結果を記録する。mode2や要求が拒否されたら失敗としてcodingへ戻し、自動fallbackしない。複数result/output marker実機fixtureが無ければ通常合格/実機未確認を分離する。通信不明時は次fresh/別会話cleanupを始めない。

各タスクは適切なLinux/Windows build/test/examples/Node無しと独立taskcheck/strict/秘密scan/local commit/cleanを経て次へ進む。最後にworkspace default/client行列、必要examples、compiled Node無しprobe、既存launcher/GUIを再確認する。Windows focus/trusted入力の不可はskip/passへしない。mac/TLS実ホスト/IME/OS clipboard/実印刷/長時間は確認できなければ未確認に残す。program側の既存GUI保留をSQL完了で埋めない。

後続T6へDatabase owner、StatementKind、Bindings、Execution/FetchBatch、NULL/mapping/unsupported、LOB unit/寿命/close、transaction completionと取消のclosed契約を渡す。T6は認証/owner/trusted configの既存境界を維持して業務/UIへ接続し、本workに旧Node互換を要求しない。公開referenceにfeature/依存・matrix・実行手順・未確認範囲を記す。

## 受け入れ基準との対応

- AC1: 入力はrequirements AC1/research F1〜F37とactual原典索引。本matrix/対象範囲/owner/後続workflowが新APIと未対応を固定し、旧互換/移行の入口を設けない
- AC2: 入力はcaller SqlText/StatementKind/Bindings、認証済みDatabase Connectionとhost reply。属性→prepare→execute/open→fetch/終端/next_result、診断と件数をpure/loopback/安全定数liveで検証する
- AC3: 入力はcaller native値とhost descriptor/indicator/row bytes。型matrixとstrict codec/共有numericがNULL/scale/byte-unit/精度/未知とmappingを区別し、合成境界とSource/native liveで確認する
- AC4: 入力はmarker/result replyで得たLOCとcaller unit位置/chunk。台帳の寿命と有界read/write/終端、close/失効/途中失敗をloopbackと安全LOC liveで検証する
- AC5: 入力はcaller TransactionOptions/commit/rollback/deadlineとCancelTicket/control connection。Delivery/完了/cleanup分離とepoch/lease/poison、送信後閉鎖を反証し、自動再送しない
- AC6: 入力は全外部長/型/metadata/SQL/値とcaller limits。保持lease＋累積work、事前allocation admission、redacted/zeroizing ownerとpure/client分離を通常/意味変異で確認し、保証限界を明記する
- AC7: 入力は同一task snapshotと合成fixture/同OStrusted native probe/明示secret provider。両OS/compiled Node無し、Source/native別経路2freshのreceiptと未確認を記録し、公開referenceと後続T6へ具体責務を渡す
