# Native hostserver client

## ライブラリAPIと境界

`ts5250-hostserver`の既定はpureコアだけです。`client` featureでTokio上のDNS/TCP/TLS接続を追加します。runtimeは呼出し側が用意し、ライブラリは内部runtime・自動再接続・自動再送・poolを作りません。

| API | 責務 |
|---|---|
| `Host::new` / `ClientConfig` | 明示接続先、serviceごとの探索/port、明示平文またはCA付きTLS、typed期限と予算 |
| `Client::prepare` | 同期system DNS設定とOS RNG readiness。8byteの準備値は消去し、接続seedへ再使用しない |
| `Client::attributes` | 資格情報を使わない属性取得と正常close |
| `Client::verify_signon` | 所有Credentials/任意factorで認証し、所有SignonReplyを返してclose |
| `Client::connect` | Central/File/Print/Database/DataQueue/Commandのseed/start認証から単独所有Connectionを返す |
| `Connection` | 返答metadata、認証version、service、明示peer参照、消費する`close`。Clone/公開汎用byte送信は提供しない |
| `CommandClient::open` | Command用Connectionを消費し、同じ認証済みsocketで属性交換する |
| `CommandClient::run_command` / `call_program` / `call_service` | preflight、通常counter、単一会話guard、完全なterminal返信と型解釈を一つの期限で扱う |
| `retrieve_definition` / `run_defined` | 定義のsize/full取得、型付き構築、任意CL送信を同じguardと期限へまとめる |
| `execute_pcml` | native PCMLの事前検査、同じguard／期限／累積Budgetでの一要求とraw／typed結果 |
| `receive_message` | 明示queue/key/wait/actionによる1回のQMHRCVMとraw/typed結果 |

TLSは`TlsTrust::from_der`へ明示CAを渡し、元hostの名前/IP SAN・鎖・時刻をrustlsで検証します。CRL/OCSPの失効照会は設定していません。検証off/custom verifier/平文fallback/OS trustや秘密設定の自動探索はありません。最初のpeer IPを属性/mapper/service間で固定し、TLS検証名は元hostを維持します。

mapperは既定449、ASCII service名とTLS時の`-s`、固定5byte応答です。無効portを拒否し、別の既定portへfallbackしません。signon属性/seed/start/EndJobはraw相関0、通常signonは1からchecked counterです。EndJobは確認済み4種のみ送信しACKを待ちません。File/Print/DataQueueはsocketを閉じます。

futureや応答途中のreadだけをdropした場合もsocketを破棄し、途中の接続を再利用しません。書込試行後は`PossiblySent`、完全に解釈した返答は`ReplyReceived`として、未送信と区別します。runtimeの協調実行が前提であり、poll停止・同期準備・固定CPU処理/OS schedulingの即時中断は保証しません。

既定frame32MiB/4096CP/64診断、exchange64frame/計32MiB、CA256枚/各64KiB/計4MiB、DNS返却32IP/server32/task8、host253byte、typed期限は最大24時間です。wire上限は縮小できます。allocation admissionで可能な箇所を`try_reserve`しますが、依存内部buffer・OS copyやOOM abortまで回復可能とは主張しません。

Credentials/factor/substituteは送信後、reply待機前に破棄します。reply/Connection/errorのDebug/Displayは秘匿表示、本文は明示borrowだけです。caller/暗号依存/OSの全copy消去は保証しません。sign-onの日付3CPは最低7byte prefixと未知尾部を保持します。

DDM専用bootstrap、HOSTCNN、token方式、SQL/IFS等の業務操作、HTTP/MCP/永続設定/新UI結線は後続の別責務です。接続成功で上位の認証・所有・信頼設定の境界を迂回しません。

## 認証済みCommand接続の利用

`Client::connect(Service::Command, ...)`が返した`Connection`を`CommandClient::open(connection, options)`へ移します。別serviceを渡すと、その接続を閉じて失敗します。再認証・別socket・暗黙のIASP変更を行いません。通常の新規接続では属性が相関1、最初の業務要求が2となり、既存counterをcheckedで進めます。終了要求は通常counterを消費しないraw0です。

`CommandOptions`は`ProgramLimits`、NLV、1回の操作の期限を持ちます。既定期限は30秒、指定できる範囲は0より大きく24時間以下です。open時にprogramのFrameBytesを`min(認証済みtransport上限, program上限)`へ下げ、要求の事前検査と受信prefix検査の双方で使います。H1の通信量予算とprogramの論理容量・保持予算は別です。大きい出力容量を指定しても、ホスト返信が受信上限に収まる保証はありません。

未対応のjob CCSIDでも属性raw/metadataを保持し、`conversion_supported=false`、`capabilities=None`を参照できます。業務操作は`Input(UnsupportedCcsid)`で送信前に拒否し、接続は維持します。暗黙のCCSID置換やfallbackをしません。`metadata()`と`limits()`はReadyの間だけ参照でき、closed後はNoneです。

| 結果 | 接続と応答の扱い |
|---|---|
| `open`の`OpenError` | 入力Connectionを消費して閉じる。属性を解釈できた場合は`attributes()`でraw keeperを参照できる |
| `OperationError::Input(ProgramError)` | その操作では送信もcounter消費も行わず、既存接続を変更しない |
| `OperationError::Conversation(ClientError)` | 期限、I/O、構造不正、相関違い、wire/raw decodeの限度超過などで閉じる。自動再送しない |
| `OperationReply` / `ServiceOperationReply` / `QueueOperationReply` | 有効terminalのrawを保持する。typed拒否でも`disposition()`がReadyかClosedかを別に確認する |
| `DefinitionOperationReply` / `DefinedOperationReply` | 取得済みraw、typed取得/構築失敗、snapshot利用、CL送信有無を分ける。cache hitだけならrawなし・NotSent |

RC0/256/260..264/771/1024/1025/1280/1281かつ既知のenvelopeだけを再利用します。771/1025はACSでは例外を返しても切断しないcodeです。native APIはJavaの例外表現を持ち込まず、raw/RCと再利用可否を返します。fatal/未知RCや保持可能なUnsupportedはraw付きClosed結果です。`Interpretation::Supported`だけでは再利用を決めません。

送信試行後は`PossiblySent`、terminalの構造解釈に成功した後だけ`ReplyReceived`です。frame全体を読んでもdecodeが失敗した場合は`PossiblySent`のままです。`ReplyReceived`やRC0は、procedure固有の成功・副作用の取消・remote job終了を意味しません。明示`Connection::close`と`CommandClient::close`の失敗はclose自身のdeliveryを保持し、過去の認証/業務応答を引き継ぎません。どちらもlocal終了でACKを待ちません。

次の関数は認証済みCommand接続を消費します。`command`は呼出し側で消去ownerへ移した文字列です。業務応答とclose結果を別々に返し、本文や診断をログへ書きません。

```rust
use ts5250_hostserver::{
    client::{ClientError, CommandClient, CommandOptions, Connection,
             OperationReply, ReplyDisposition},
    program::wire::MessageOption,
};

pub async fn command_once(
    connection: Connection,
    mut command: zeroize::Zeroizing<String>,
) -> Result<(OperationReply, Option<Result<(), ClientError>>), Box<dyn std::error::Error>> {
    let mut client = CommandClient::open(connection, CommandOptions::default()).await?;
    let result = client.run_command(std::mem::take(&mut *command), MessageOption::All).await?;
    let close_result = if result.disposition() == ReplyDisposition::Ready {
        Some(client.close().await)
    } else {
        None
    };
    Ok((result, close_result))
}
```

`call_program`は`ProgramName`と`Vec<Parameter>`、`call_service`は`ServiceProgramName`、明示CCSIDの`ProcedureName`、引数、`&[PassMode]`、`ServiceOptions`を受けます。serviceはpureなQZRUCLSP planを同じ通常program ownerへ渡します。[値・ABI・rawの契約](native-program-values.md)を参照してください。

`ServiceOperationReply::reply().value_result()`は、host RC非zeroならOk(None)、API拒否ならOk(Some(values))で`values.api_rejected()==true`かつ`returned()==None`、型解釈失敗ならErrです。元のrawは残ります。APIが拒否しなかった場合の整数とerrnoは別々の値で、errnoや整数0から業務成功を推定しません。有効wire上の型解釈失敗だけなら、期限内に限りReadyを維持できます。

CommandClientの業務操作はpreflight前に絶対期限と操作用Budgetを一つ作ります。要求準備、送受信後のraw/descriptor/RLE所有、定義の二往復、XML/snapshotコピー、CL構築、queueのreturned imageまで同じmutable Budgetで課金します。返信ごとにTotalBytesをリセットしません。transportの累積通信量予算とは別の軸であり、各capの最大値の組合せを必ず受理する保証ではありません。

絶対期限は送受信・同期decode・型解釈・最後のReady復帰まで共有します。guardのdropでlocal socketを閉じます。同期CPU処理の即時中断は保証しませんが、その処理が遅れて完了しても期限後にReadyへ戻しません。owned command文字列は`run_command`呼出し時に消去ownerへ入り、未pollのfuture破棄や早期拒否でも消去します。callerが持つ別コピーは保証外です。

1要求1terminalで、余分な返信を継続返信として収集しません。古い相関の余分なframeを次の要求のreadで検出した場合、その次の要求は既に送信され得ます。閉じた後に成功・未実行を推定したり、自動で同じ要求を再送したりしません。定義取得は明示した2要求、queueは1要求です。PCMLも同じ一要求経路を使います。閉じたreadonly/own-QTEMPのcompiled program probeとNode不要の実行harnessは[専用reference](native-hostserver-program.md)を参照してください。任意業務の公開入口、HTTP/MCP/設定/UIへの結線は後続の別責務です。

## PCMLの同接続実行

`execute_pcml(CompiledProgram, InputValues, MessageOption)`は現在の認証能力と操作上限でprepareし、元入力を応答待機まで保持せず、既存guardで通常program／service要求を一つ送ります。raw受信とtyped解釈も同じ累積Budgetと絶対期限の内側です。`PcmlOperationReply`のdisposition／deliveryと、`reply().value_result()`のNone／typed拒否／全成功を別々に確認します。型解釈に失敗しても元rawを保持し、再送しません。[対応範囲・Rust例・保証限界](native-pcml.md)を参照してください。

## 定義取得、型付きCL、接続内snapshot

`retrieve_definition(target: CommandName)`と`run_defined(target, Vec<ClArgument>, messages)`は既定で`DefinitionPolicy::Refresh`です。`*_with_policy`へ`ReuseSnapshot`を明示すると、exact keyのhitだけを再利用し、missなら通常の取得へ進みます。最新のhost定義との一致を保証するpolicyではありません。

取得はQSYS/QCDRCMDDのDEST0100/CMDD0100に限り、receiver8のsize要求、そのavailable＋8を指定するfull要求の2回です。確認済みの通常形はavailable＝XML byte数＋8、returned＝XML byte数で、fullのoffset8からreturned範囲を読みます。fitする増減は許可し、不足が数値で確定した場合だけ`ChangedDefinition`です。短い/矛盾した寸法、上限超過、不完全UTF8はtyped失敗でrawを残し、第三要求を自動送信しません。CMDD0100でもhostがCHOICEPGMを呼び得るため、定義取得を無副作用とは保証しません。

`DefinitionOperationReply`の`size_reply()`/`full_reply()`は実際に受けたrawだけを返し、`snapshot()`は共有するimmutable `Arc<CommandDefinition>`又はtyped失敗を返します。host拒否はOk(None)です。XML syntax/定義identity/予算等のtyped拒否は取得済みrawを失わず、`OperationError::Input`へ戻しません。要求したCmdNameとliteral libraryは返却定義と照合します。検索tokenも確認済みの返却形と照合し、別targetへ黙ってredirectしません。

`DefinedOperationReply`は`retrieval()`、`build_result()`、`execution()`を分けます。取得できなければ構築を試さず、構築/CL準備のtyped拒否ならCLは未送信です。raw取得がある場合はそれを保持します。`execution()`がある場合の最終delivery/dispositionはCL要求のものです。後続wire失敗を先行queryのReplyReceivedで底上げしません。

cacheはそのReady接続だけにあり、requested command/libraryのexact token、job CCSID、認証VRM、DSをkeyにします。最大16件・raw XML合計1MiBです。全business sendの直前に共通経路で全削除し、size/full query自身にも適用するため、通常は最後に正常取得した1件だけが残ります。送信しないpreflight拒否やpure構築で消去せず、close/dropで失います。cache hitのみの取得は`cached()==true`、rawなし、Delivery::NotSentです。cachedな定義からCLを送れば、その実送信を報告してcacheも無効化します。

CL構築は既知metadataの事前検査です。未知条件を省略して成功させず、hostの全validationを代行しません。literal targetはlibrary/name、確認済み`__LIBL`は`*LIBL/name`です。Currentの`*CURLIB`定義取得とsnapshotは対応しますが、現行CL builderはCurrentをUnsupportedにし、裸名やLIBLへfallbackしません。型・字句・XML上限は[値と構築の契約](native-program-values.md)を参照してください。

## Message queue受信

`receive_message(QueueName, ReceiveOptions)`は同じ認証済みsocketでQSYS/QMHRCVMを1回だけ呼びます。`ReceiveOptions::new(receiver_capacity, selector, key, wait, action)`はreceiver176byte〜8MiBを検査します。上限は`ProgramLimits`でさらに縮小できます。

| 入力 | native契約 |
|---|---|
| Selector | Any/First/Last/Next/Previousだけ。First/LastはAbsent、Next/PreviousはBytes又はBeginningが必須 |
| KeySelection | Absentはblank4、Beginningはzero4でNext/Previous専用。Bytes(MessageKey)の全bitを保持し、zeroをAbsentへ変えない |
| Wait | NoWait、Seconds(1..86400)、Forever。Absent以外のkey指定ではNoWaitだけ |
| Action | Same/Old/Remove。全て1要求で、取消/期限切れの後も再送やcleanup要求をしない |
| conversion CCSID | optional第10引数。`with_conversion_ccsid`で0..i32::MAXを明示。native未対応codecでも勝手に置換せずhostへ渡す |

Foreverはhostへ-1を送りますが、localな操作期限を解除・延長しません。期限切れや取消後のremote処置の完了は不明です。

`QueueOperationReply`はraw/typedの`QueueReply`、`disposition()`、`delivery()`を分けます。`QueueReply::value_result()`はhost RC非zeroならOk(None)、それ以外はAPI拒否・empty・messageを分けたviewです。API errorのprovided/availableは`api_error()`で別に確認できます。providedを8や成功値へ補完しません。

messageの`partial()`とpart別returned/availableを確認して、Data/Text/Helpを明示borrowします。返却metadataやCCSID65535はopaqueに保持し、text欠落時にdataへfallbackしません。Removeの返却keyは`ReturnedKey::Invalidated`、Same/Oldはhostのkeyをそのまま返します。Removeでも明示raw key borrowは可能ですが、再利用可能とは扱いません。

有効terminal後の範囲・image確保上限等のtyped拒否はrawを保持し、期限内ならReadyで返せます。wire構造/相関/受信Budgetの失敗はClosed/PossiblySentです。型解釈が期限後に終わった場合はReplyReceivedのまま閉じ、Readyへ戻しません。client/API/queue/procedure固有の成功をRC0や整数0だけから推定しません。

## 検証用client probe（schema v1）

`hostserver_client_probe`は、`Client::attributes`、`verify_signon`、`connect`と正常closeを呼ぶ検証用exampleです。業務要求やGUIは提供しません。入力・資格情報・CAはstdinから明示し、probe自身による環境変数・秘密ファイル・旧設定の探索は行いません。DNSが必要な場合のsystem resolver設定とOS乱数準備は、通常のclient APIが担当します。

```sh
cargo build -p ts5250-hostserver --features client --examples --offline --locked
cargo test -p ts5250-hostserver --features client --all-targets --offline --locked
```

blackbox試験は事前buildしたexampleを絶対pathで起動します。WindowsもWindows用成果物を同じtarget-dirへ事前buildしてください。`--offline`には依存cacheの準備が必要です。通常試験は合成loopback peerを使用し、Java・Node・ACS・外部ホストを使いません。

引数は受け付けません。次は通信しない最小要求です。hostはASCII byte配列です。

```json
{"version":1,"config":{"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[]},"operations":[]}
```

exit0と`{"version":1,"results":[]}`を返します。

### 入力

トップレベルは`version`、`config`、`operations`の3項目が必須です。JSON整数とfloatは区別し、負数・`-0`・overflow・未知field・重複field・null・余分なJSONを拒否します。optional fieldは欠落時だけ既定値になり、明示nullは受け付けません。

| config field | 契約 |
|---|---|
| `host` | 必須。ASCII byte配列。native `Host`のDNS名／IP検査を適用 |
| `security` | 必須。`"plaintext"`または`"tls"`。失敗時の平文fallbackなし |
| `ca` | 必須。DER byte配列の配列。plaintextは`[]`だけ、TLSは非空の明示CA。最大256枚・各64KiB・計4MiB。全入力1MiB上限も適用 |
| `ports` | optional object。`signon/central/file/print/database/data_queue/command/mapper`だけ。指定値は整数1〜65535。省略したserviceはDiscover、mapper既定449。未知の既定service portへfallbackしない |
| `timeout_ms` | optional integer、1〜30000。指定時はoverallと全stageへ同じ時間を設定。省略時はclient既定overall30秒、DNS/TCP/TLS/handshake各5秒、operation30秒、close2秒 |

operationsは次の閉じた形だけです。

- `{"kind":"attributes"}`
- `{"kind":"verify_signon","user":[u16...],"password":[u16...]}`
- `{"kind":"connect","service":"central","user":[u16...],"password":[u16...]}`

credential操作にはoptional `factor:[u16...]`を追加できます。serviceは`central/file/print/database/data_queue/command`です。user・password・factorはUTF16 unit配列で、孤立surrogateを拒否します。factorの欠落はNone、空配列やnullは拒否です。native資格情報型による正規化・長さ検査も通信前に行います。交渉したpassword levelに固有の不適合は、その後のAPI拒否として返る場合があります。

stdinは1MiB、operationsは64、credential操作は16までです。全JSON、型、設定、全資格情報と最大receipt容量を検査・予約してからclientを準備します。後方の不正入力がある要求では前方の操作も通信しません。空operationsではclient準備も不要です。

probeはcurrent-thread Tokio runtimeを所有します。各操作にはclientの絶対期限が適用されます。connectのbootstrapと、その後の明示closeはそれぞれ独立した期限を持ち、合計がtimeout_ms以内であるという契約ではありません。全要求の操作数と各操作の時間は有界ですが、同期準備・固定CPU処理・OS schedulingまで強制中断する保証ではありません。

### 出力と終了code

通常出力は`{"version":1,"results":[...]}`です。各結果の`kind`は入力の閉じた操作名、`ok`はbooleanです。

成功結果はRC・parameter/diagnostic数・closedだけに加え、attributesではversion/level/MFA/seedの有無、sign-onではCCSIDとuser/jobの有無、connectではserviceとuser/jobの有無を返します。connectはmetadataを採取してからcloseを待ち、close失敗を成功へ変えません。`closed:true`はlocal接続の終了であり、remote jobの終了ackではありません。

API失敗は固定`error`、`phase`、`delivery`、`closed:true`、`host_return_code`を返します。deliveryは`not_sent/possibly_sent/reply_received`です。host RCやoptional metadataの欠落は出力nullとして保持します。入力nullの拒否とは別の契約です。

準備時のDNS設定／乱数等の環境失敗はexit1、`{"version":1,"error":"prepare_failed","failure":{...固定失敗metadata...}}`です。入力不正と混同しません。

| exit | 意味 |
|---|---|
| 0 | 全操作成功 |
| 1 | API／準備／close失敗。結果は固定metadataだけ |
| 2 | schema・型検証・入力／操作数／出力事前容量の拒否。固定`{"version":1,"error":"invalid_request"}` |
| 3 | local I/Oまたはruntime構築／publication失敗。固定stderr |

引数不正はstdinを読まず固定stderrとexit2です。出力は64KiB以内の完全JSONを組み立てて最後に書きます。最終write/flush失敗で部分JSONが残る可能性があるため、受信側は終了codeと完全なJSONの両方を検査してください。exit3や不完全出力は結果に使いません。

host・peer・user/job・日付・診断本文・資格情報・seed・frame・substitute・digestは出力しません。秘密配列・stdin・UTF16変換は消去ownerで保持し、配列拡張時も旧allocationを消去します。serde内部、caller、OS、暗号依存内部の全copy消去は保証しません。

以下のT6/T7/T8はH1認証client時点の履歴で、上のCommandClientの試験件数とは別です。

以下は認証client workのT6時点のsnapshotです。その後の正式統合結果は次節、現在のprogram consumerとprobeは[現行手順](native-hostserver-program.md)を参照してください。

T6の通常試験はLinux/Windowsで各98件（追加はprivate3/blackbox6）、同じ13成果物をNode無しPATHから再実行して成功しました。pure構成は54件でI/O依存を持ちません。8変異をcompile後のruntime失敗で検出し、コードとexampleを復元しました。T6独立点検は指摘0です。証跡は `.aidev/works/20261116-native-hostserver-client/t6-verification.json`。正式test/review・全workspace・live検証は後続工程で行います。実機TLS・macOS・業務操作・GUIの成功を主張するものではありません。

## 認証client時点の統合検証記録と後続

以下は認証client workで日付修正3399fcf後に確認した履歴です。現行の定義/CL/queue consumerの正式test/reviewや親の実機統合を、この件数へ加算しません。default/client/no-defaultは重なる構成で、件数を合算したunique coverageではありません。Node無しの行も同じcompiled試験の再実行です。

| 構成 | Linux | Windows |
|---|---:|---:|
| workspace default | 480 | 479 |
| workspace＋hostserver/client | 524 | 523 |
| 同client成果物をNode無しPATHで再実行 | 524（55成果物） | 523（55成果物） |
| hostserver no-default | 55 | 55 |

各行はfail/ignoreとも0。fmt、workspace build、必要examplesの事前build、両feature行列のclippyも成功しました。Node/npm/npx無しPATHと新targetでclient examplesを両OSでcold buildしました。これは全GUI workspaceのcold buildではありません。

Linux専用XvfbでHTTP/Tauri起動5scenarioとSCS4case85step/7font候補、Windowsで現行launcher5scenarioとhelper型検査を確認しました。Windows standalone停止は強制終了でありCtrl+Cのgraceful停止とは扱いません。Windows SCSのtrusted-inputはdisplay-input workの既存検証で、T7で再実行したとは扱いません。

許可済み実機へ、rootがACS同梱JTOpen／Native Linux／Native Windowsの3経路を各2反復しました。各回の単独sign-onと全6serviceの認証接続・正常local closeが成功しました。高位JTOpenには独自の追加sign-on/cache手順があり、wire同一性の比較ではありません。業務要求・host資産の作成変更は行っていません。実資格情報/実reply/seed/date/identifier/digestは追跡せず、閉じた成功分類だけを保存しています。

初期Native signonは日付CPのexact7検査で失敗しました。Source原典、本文を残さない2実接続の構造観測、2fresh JVMの33合成条件で訂正し、T8の回帰・変異を通してから上記の実機確認をやり直しています。初期失敗は消していません。

証跡はworkの`t7-verification.json`、`t7-live-verification.json`、各OS matrix/smoke receiptとT3〜T8の個別変異記録です。正式testは6AC pass、正式reviewはmust/should/nitとも0で通過しました（test-result.md/review.md/walkthrough.md）。親T3はlocal deliver時に同期し、途中push/PRは行いません。後続serviceはcrate内の所有frame/exchangeとこの認証済みConnectionを実consumerへ結び、bootstrapやtransportを複製しません。DDM専用bootstrap/HOSTCNN/token/SQL・IFS、新UI・HTTP/MCP・設定保存は後続です。Command/program/service/定義/queueの現行APIは上の節を参照してください。

実機TLS、macOS実機、date尾部の意味、WindowsでOS自体が発生させるpartial-writeの実観測、OS IME/clipboard/実印刷/PDF/長時間運転は未確認です。T3のpartial-writeは明示したtest-only adapterによる故障注入で、native OS現象として数えません。

## Program consumerの検証口

`hostserver_program_probe`は既存client probeとは別の閉じたrequestです。標準job/getter/command定義をRAM比較するreadonlyと、作成成功・同一job確認に限って削除するown-QTEMP queueを実行します。PCML/通常service/定義CL等が同じCommandClientを通ります。一般host commandや外部PCMLをstdinへ受け付けません。native両OSの事前build、self-check、bounded process harness、後続責務は[programと検証手順](native-hostserver-program.md)へ集約しています。
