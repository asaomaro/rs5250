# 設計: native Databaseの所有とcodec境界

## アーキテクチャ概要

新しい`database`はpure default、`client::database`だけが認証済みsocketを消費する。共有するDecimalは`numeric`へ移し、ProgramとSQLが所有元を直接使う。変換表/逐次文字変換は`ebcdic`だけが所有する。既存事実はdesign E1〜E7/research F1〜F38、未確認範囲はresearch回答表とdesign matrixに従う。これは未実装の構造仕様である。

```mermaid
flowchart TD
    Program[program values / PCML] --> Numeric[hostserver numeric]
    SQL[database pure wire / format / row / value] --> Numeric
    SQL --> Codec[ebcdic strict / strict_stream]
    SQL --> Secret[hostserver SecretBytes]
    Session[client database session] --> SQL
    Session --> Registry[private resource registry]
    Session --> Framed[private FramedConnection / Exchange]
    Cancel[one-shot CancelTicket / gate] --> Framed
    Cancel --> Gate[operation epoch / lease / poison]
    Session --> Gate
    Output[owned batch / diagnostics] --> Retained[pure retained ledger]
    Session --> Retained
```

図のCancel→Framedは、callerから消費した専用control接続へのみ。targetのsocketをticketへ複製/共有しない。pure SQL/Programからclientへの辺は無い。

## コンポーネント / モジュール

### C1: `hostserver::numeric`

`Decimal`（sign/zeroizing digits/scale）、`NumericError`とcount/validate/encode/decode packed/zonedのallocation-free kernelを所有する。sign nibble/negative zero/精度63/scale検査と既存Programの受理集合を維持する。Decimalの所有入力parse/newもこのmoduleに移し、ProgramError/DatabaseErrorは各adapterでNumericErrorを閉じたkindへ変換する。

Program固有Value/ValueType/limits/text paddingはProgramに残す。SQL専用のinteger scale/日時/NULL/row/LOCはdatabaseに置く。既存Program import/試験/PCML/examplesを所有元直参照へ移し、旧`program::values::Decimal`のalias/reexportを残さない。移動前後のpure fixtureとProgram既存回帰を比較する。

### C2: pure `database::{limits,error}`

`DatabaseLimits`はdesignの既定/absolute上限と相互関係を検査する。absolute capはframe/expanded/row/value各16MiB、SQL text各2MiB、column/marker各4096、statement256/result512/locator4096、chunk1MiB、保持64MiB、operation work128MiB、execution work512MiB/rows100万/results512、session work2GiB、各countはusize/u64 checked変換で32bit overflowも拒否する。callerの引上げはこの範囲内のみ。

`RetainedLedger`はstdのArc＋短い同期lockを使う。`RetentionLease`は非Cloneでbytes/entriesを課金しDropで返す。新container/容量増加は予約前に上限check、try_reserve後に実capacityを検査、余分capacityを課金できなければzeroize/dropして拒否する。成功として返却される上限を保証し、allocatorが要求以上を一時確保する瞬間まで完全制御できるとは言わない。ownerのbytesと要素containerの両方を数え、共用raw backingは一つのleaseをArc ownerに持たせ二重課金しない。Arc/固定control block等の固定costも定数課金し、allocator内部は保証外。

`WorkBudget`はoperation/execution/sessionの3段にchecked加算する。frame受信前はheader長、展開前は宣言長、count/emitは各走査長、typed allocationは実capacityを課金。小さいreplyや空rowでもframe/operation単位costを消費し、累積をfreeで戻さない。mutex poisonは回復推測せずLimit/Internalで閉じる。

`DatabaseErrorKind`はInvalidInput/InvalidLength/Overflow/Limit/Allocation/UnsupportedType/UnsupportedCcsid/InvalidValue/MappingError/UnsupportedCapability/StaleResource/WrongOwner/Busy/Closed等。外部文字列を含むcause/backtrace-contextを自動付加しない。

### C3: pure `database::{wire,attributes,rle,diagnostic}`

~~requestは40byte template~~。request/replyの固定部は共通header20byte＋SQL template20byte（parameter開始40、F2/F3/F45）。方向/operationごとのCP builderとreply ID0x2800の順序付きTLV viewを分ける。`RequestPlan`はpreflightでencoded length/CP数を数え、secret requestを確保して相関0でencodeする。clientがchecked correlationを決めて固定位置をpatchするだけで、lease後のallocationをしない。既存begin_exchange factoryはpreencoded ownerを渡すclosureとして使える。

`ReplyEnvelope`はSecretBytes backing＋検証済みrange索引。まず物理header/CP境界/declared長/圧縮flagを検査し、必要時だけ別leaseのexpanded backingを作る。unknown CPは有界rangeとして保持し、未対応critical形式ならconsumerへUnsupportedを返す。SQLCA/message/format/data/LOBは方向ごとのCP判定で混同しない。SQLCA短形/複数診断は明示enum、必要fieldを欠く短形をfullとして読まない。

request RLEはpolicy明示時だけ閾値/bitmap/CP3832を適用、通常plain。replyのRLEとold/VLFは別判定で、old/VLFはUnsupported。RLE count×2をcheckedで先にwork/outputへ課金し、宣言長と生成長の完全一致を検査する。元rawとexpandedを同時保持する最大量も課金する。

### C4: pure `database::{format,row,value,lob}`と`ebcdic::strict_stream`

formatはoriginal/extended/superのparserを分けて共通`DescriptorSet`へ落とす。field offset/record stride/nullable/length/CCSID/scale/precisionと名前rangeを保持し、metadataが安全なrow分割を保証できることを全checked演算で検査する。SQLDA package/variable/array/VLFは通常scalar parserへ入れない。

rowはindicator領域→各spanの順で検査する。private`DecodedCell`はScalar/Null/MappingError/Unsupported/Locatorに分かれる。private Locatorは一時handle/descriptorで、単独のremote操作能力やpublic constructorを持たない。clientが台帳へ登録した行LOCだけをpublic`ResultCell::Lob(OutputLobToken)`へする。出力marker LOCはdesignのUnsupported境界で処理し、台帳の架空resultへ付けない。

scalar decoderはdescriptorが示す正確なspanだけを受ける。numericを利用して丸め無しdecimal、unscaled整数＋scale、float raw bitsを保持。Date/Time/Timestampは固定桁と範囲を検証したsecret component ownerで、hour24/fraction12を保持しOS timezone/calendarへ変換しない。textはStrictCodecでcount/emit、固定paddingをtrimしない。unknown typeはspanが安全に分割できる場合だけrawとして返す。

LOB parserはhandle/offset/unit/current length/chunk bytesを別に保持する。encoded chunkはzeroizing owner、TextReaderは`StrictStreamDecoder`を所有する。decoderは既存strict mapping表/規則を再利用し、UTF8最大3byte、UTF16最大3byte（surrogate/odd）、mixed DBCSのshift flag＋最大1byte pair、pure DBCS最大1byteをcarryとする。count/emit間にstateを二重進行させず、cloneableな小さい非秘密stateの仮計算→出力admission→state commitで原子的に進める。carry bytesはsecret/zeroizeし、finalizeで未完了を拒否する。未知codecのstream fallbackは無い。任意分割fixtureと全分割点でfull StrictCodec結果に一致させ、raw API成功とtext完結成功を分ける。

### C5: `client::database` session / options / registry

public moduleを所有入口とし、新型を別domainへ再輸出しない。`DatabaseOptions`はlimitsと属性/transaction policyを検証する。design概念署名のpublic`client::database::Deadline`は既存private`client::config::Deadline`の薄い包装で、constructorが非zero/最大1日のdurationを検証し、その内部ownerをoperation全体で共有する。private型をpublic署名へ漏らさず、別timeout実装やdeadlineの各往復リセットをしない。

DatabaseはFramedConnection/metadata/peer/prepared context/attribute capabilities、Registry、RetainedLedger、SessionWork、operation gateを所有する。`Connection::into_database_parts`は既存CommandPartsと別のprivate型。Service照合/cap縮小に失敗したconnectionは消費/dropされる。`Client`に新設Arc<PreparedContext>を一つ持ち、bootstrapでConnectionへcloneする。Client自体へ新規Clone公開を加えず、同じClient::connect複数回で同identityを渡せる（D18の「cloneした同Client」はidentity cloneを指す実装方針でありClientに既存Cloneがあるという事実ではない）。contextはcredentialsを保持せず新prepareごと別identity、target/controlのpeer/service/identityを検査する。

Registryのentryは`{slot,generation,parent,state,host_ids,retention_lease}`。statementはRPB/marker descriptor、executionはstatementと申告result数/予算、resultはexecutionとcursor/column format/row progress、input LOCはstatement+marker slot、output LOCはresultが親。子をcloseするとtoken世代を直ちに失効、remote outcomeがUnknownならhost IDを再利用しない。世代はu64checked、slot/ID上限を超えたら新資源を拒否、相関世代exhaustionは会話を閉じる。各LOC tokenにも局所identityがありhandle同値だけで合流しない。

public tokenは非Clone/非Serialize/redacted。tokenをdropしてもremote cleanupは起きず台帳が残る。ResultCell/FetchBatch等がRegistryへloanを保持する必要はなく、保持ledgerのleaseは独立なので返却値を保持して次操作ができる。tokenの親が失効すれば値のscalar/rawはまだ明示borrow可能、remote LOC操作だけStaleになる。

### C6: `client::database::{statement,result,lob,transaction}`

全network mutationはDatabaseの`&mut self`を受けるprivate methodに集約。RPB create→prepare/marker→descriptor変更→execute/open/fetch→result close→descriptor delete/RPB deleteの順序を個別stateで確認する。Source高位no-replyの再現を目的にせず、F37で確認したcreate/close/deleteの明示ackを使う。実機拒否を自動no-reply fallbackしない。

prepareとmarker describeはstatement台帳の同じownerへ保持する。executeはdescriptor方向を検査し、scalar/input LOC/default/unassigned/output予約をRequestPlanへ渡す。Query/Change/Callだけ実行し、Set/Connectionはprepare以前にNotSent/Unsupported。Callのscalar outputはExecution内のbounded slotで返し、LOB output markerは事前なら拒否、事後ならpartial結果＋Closed/remoteUnknown（design D21）。複数resultのnext_resultは現resultを明示closeできるまで進めず、結果数/総workをExecutionに蓄積する。

fetchのclass1/100、class2/701、class2/700はrowと終端を別に扱い、reply内全rowと診断を検査してからReadyへ戻す。700のcursorclosedは既知失効として台帳を更新する。既知host/SQL refusalsの再利用表はoperation別に、state/診断の整合が証明できるcaseだけReady、未知拒否はClosedとする。汎用u16 command RC表は使わない。

LOB read/writeは親/token/unit/capを送信前照合し、inputのBinary/SBCS/UTF16整合chunkのみwrite。output LOC/mixed任意位置writeは事前Unsupported。length照合は各read/ack単位、finalize/limit到達/EOFを分ける。freeはclose済みparentに対するKnownGoneと成功ack/未知失敗を分ける。entryを消すことで失敗を隠さない。

transaction境界を送る前に開いているrow result/LOCを明示close/freeし、全cleanupの成功を確認する。失敗ならcommit/rollbackを送らずClosed/cleanup結果を返す。input LOCも事前freeしてtokenを失効する。境界成功後、statement prepared metadataを再利用できる既知条件だけ残し、それ以外は要reprepareとする。host寿命を推測せず、hold/persistは要求しない。callerへtransactionによるlocal失効を通知する。drop/closeは暗黙commit/rollbackを送らず、normal closeはlocal完了でremote job終了ackを主張しない。

### C7: `client::database::cancel`

`OperationGate`はArc<Mutex<GateState>>、tokenとPendingOperationだけが同epochを共有する。stateはepoch/phase(Pending|Active|Settled)/cancel(None|InProgress|Done)/write_attempted/poison。機密job IDは独立secret Arc ownerで明示消去、Debugに含めない。epoch再利用/wrapは無い。

PendingOperationはpreencoded request/operation情報と`&mut Database`を保持し、runへ移譲する。未poll dropはReady、run中socket lease取得後は既存Exchangeのclose動作。runはgateでActiveへ進め、完了時同lockでSettledにする。ticket発行は一度のみ。台帳・予算reserveができないPendingを作らない。

PendingOperationからrunへ一つだけ移す`OperationEpochGuard`が全終了経路を所有する。未poll PendingのDropはgateをSettledにしてepochを失効し、未取得socketはDatabaseへ残す。runの正常return/早期error/未poll futureのDrop/Active中のfuture Dropも同guardが同じlockでSettledへ進める。ActiveのDropでは先にSettledを公開し、続いて所有Exchange/streamをDropして物理closeする。受信途中のsocketをReadyへ返さない。cancel leaseが併存してもepochはSettledにし、そのleaseは保持したままなので別操作はBusy/poisonで拒否される。guardを複製せず、handoffはOption::take等で一度だけ移し、通常完了の明示settle後のDropは冪等とする。

CancelLeaseの取得はActive照合と同lockで行う。control setup/write/readをawaitする間lockを持たず、target完了してもcancel leaseが残る間は新PendingをBusy拒否する。controlへのcancel1818のwriteを始める直前に同lockでepochがなおActiveであることを再検査し、SettledならNotSentで終了する。Activeの場合だけgate.write_attemptedを立て、この時点以降はtargetの次業務操作を永久禁止にする。control setupの失敗と実cancelの送信不明は分ける。設定要求しか送っていない場合はcancel NotSentで対象結果に従える。

lease Dropはwrite_attemptedならpoison、そうでなければlease解放。元runが先に完了してsocketをsessionへ返していても、次操作入口が同gateを検査してpoison時にtake/dropする。元runがまだleaseを所有する場合は完了/drop時に返却せず閉じる。ticketが対象run終了後に始まった場合はStale、cancel packetを送らない。ack成功もtargetは再利用せず、original replyとCancelRequestedを別返却する。controlのclose結果は独立receipt。remote job停止/CL中断を保証しない。

## 処理フロー / シーケンス

```mermaid
sequenceDiagram
    participant U as caller
    participant DB as Database
    participant G as operation gate
    participant T as target socket
    participant C as caller-owned control
    U->>DB: start_execute (validate / budget / encode)
    DB->>G: reserve Pending epoch
    DB-->>U: Pending + one ticket
    U->>DB: run(deadline)
    DB->>G: Active
    DB->>T: request
    U->>G: cancel ticket / Active lease
    G-->>C: identity checked control ownership
    C->>G: mark cancel write attempted
    C->>C: cancel request / bounded reply
    T-->>DB: original reply or failure
    DB->>G: Settled
    DB->>T: close after cancellation attempt
    DB-->>U: original outcome + cleanup status
    C-->>U: CancelRequested or uncertainty
```

cancel packetの実送信先はcontrol socket、対象指定は封印job ID。図のself-callはcontrol上のremote exchangeを省略したもの。cancel lease/settledのraceをowned loopbackのbarrierで両順に検査する。

## 設計判断

D17〜D22が選択/棄却案と根拠。public Deadlineはtimeout機構の複製を避ける包装、retentionは返却値を含めた共通ledger、workは会話全体で単調、remote ownerはDatabase台帳一つにした。rootが原典/実測を担当し、内部一貫性の別コンテキスト点検だけを委譲する。design doccheck上限後のLOC/kind修正は本構造でも明示した。

## tasksへの申し送り

C1数値所有移動、C2〜C4 pure wire/format/value、C5/C6基本会話、LOB、transaction/cancel、probe/公開手順のproducer→consumerで実装する。子分割の採否はtasksで判定。単独で配布できる数値移動のようなrefactorを独立subtaskにはしない。各タスクは独立点検/適切な両OS検証/strict/明示stage/秘密scan/local commit/cleanを通す。親統合はdefault/client全体・必要examples・Node無し・Source/native2fresh安全live・GUIと外側T5台帳を担当する。

通常fixtureはraw合成/owned loopback、実際のwire/SQL/識別子/値は追跡しない。意味変異はrootが一件ずつ実行・復元し、author編集中にCargo/fmt/mutationを走らせない。Source/plain/RLEの境界・scale/NULL/寿命/取消の限定保証を公開referenceへ同期する。新Phase語彙/最大failure容量/事前buildを対資産へ漏らさず、remote無し/途中push禁止を維持する。
