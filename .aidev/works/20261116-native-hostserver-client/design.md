# 仕様: nativeホストサーバー接続と認証

## 概要
H0のpure認証/handshake/frameを実consumerに結ぶ。caller-owned Tokio runtimeでDNS→port mapper→TCP/TLS→認証→単独所有のConnectionを構築する。同期準備と非同期ネットワークを分け、部分通信/取消では接続を破棄する。新規native APIだけを提供する。D3–D5はautonomousの設計方針で、人間承認済みとは扱わない。

## 設計方針
- Cargo feature `client` はdefault off。pure auth/handshake/wireからI/Oを参照しない。依存候補の採用版はdependency-candidates.json記載のTokio 1.54.1/Hickory 0.26.3/rustls 0.23.46/tokio-rustls 0.26.6/getrandom 0.4.3。rustlsは明示Ring provider、std/tls12、不要default機能を無効化する
- resolverのbackground taskはlookupごとのscopeに所有させ、終了/Dropでabort、再spawnを拒否する。OS blocking lookup_hostとdefault global resolverを使わない
- 検証TLS constructorは明示CAを要求する。Plaintextは別constructor、証明書検証offや失敗時平文fallback無し。CAファイル/OS store取得は上位責務
- H0型を直接使い、秘密計算・LLCP解析を複製しない。旧Node数値/エラー文字列の未使用base helperは撤去する（D5）

## 対象範囲
- `crates/hostserver/Cargo.toml`, workspace Cargo.lock、feature gateの`src/lib.rs`
- pure `src/portmap.rs`、I/O `src/client/{mod,config,error,dns,transport,frame,bootstrap,connection}.rs`（下位分割は同責務内で可能）
- `tests/client_*.rs`、private transport/connection試験、`tests/data/port_mapper.json`、合成TLS certificate fixture、`examples/hostserver_client_probe.rs`
- `crates/base/src/{lib,errors}.rs`、削除`tcp_keepalive.rs`とその専用support_contracts試験。README/検証手順、親T3台帳はdeliverで同期
- SQL等service業務、DDM専用接続、HOSTCNN、token、UI、永続設定、旧互換入口は追加しない

## 依拠する既存の事実
- H0 `auth::{Credentials,AdditionalFactor,Seed,PasswordLevel,password_substitute}`、`handshake::{encode_signon_attributes,encode_seed_exchange,encode_signon,encode_start_service,encode_close}` は現物直読済み。request.rsのcorrelationはcaller指定、start factorはnegotiated Some(true)を要求する
- H0 `handshake::decode_attributes/decode_seed_exchange/decode_signon/decode_start_service` は所有replyとhost return codeを返す。`wire::Header::decode_prefix` は上限を確認する。`secret::SecretBytes` はDrop消去/Debug非露出でCloneを持たない
- `handshake::Service` はCentral/File/Print/Database/DataQueue/Commandの6種、`CloseService` はCentral/Database/Command/Signon。DDM/HOSTCNN bootstrapの実装はlib.rs/handshake全体に無い
- ACS同梱jt400のPortMapper/AS400ImplRemote/AS400NoThreadServer/AS400ThreadedServer/ClientAccessDataStream直読、公開同版sourceとbytecodeの併読箇所はresearch F3–F7とprimary-sources.json。mapperは生ASCII service名→5byteの`+`/BE32port、通常449、TLS名は-s。属性/seed/start/EndJobはraw correlation 0、正常終了4種はEndJob送信のみで返答を待たない（research F11で通常counterとの混同を訂正）
- research F8–F10とfeasibility-observations.json: scoped DNSのUDP/TCP取消とsystem DNS解決をLinux/Windows各2processで確認。TLSは型構築までで実peer未確認
- live-anonymous-observations.json: 平文の匿名属性と全6service seedを複数経路/反復で観測。認証/start/TLS/Native I/Oの成功を意味しない。初期失敗は原因未確定のまま保持
- `base::tcp_keepalive`, `base::errors::{describe_socket_error,with_socket_hint}` は全crates rgでsupport_contractsだけが利用。base-support D8の撤回に従い削除する

## インターフェース / データ構造
### 公開native契約（feature client）
- `ClientConfig::tls(host: Host, trust: TlsTrust) -> Result<Self, ClientError>` と `ClientConfig::plaintext(host: Host) -> Self`。hostはASCII DNS名/IP、長さ1..253、空白/NUL/URL/port混在を拒否し、Debugでは値を隠す。国際名は上位がASCII化する
- `TlsTrust::from_der(certs)` は空を拒否し、最大256枚/合計4MiB/各64KiBを構築前に検査、CAとして受理できない証明書を無視せず拒否。custom verifier/任意rustls ClientConfig受入は設けない。TLSのServerNameは元のhost、接続IPへの置換無し。明示IPならIP SAN検証
- `PortSelection::{Discover,Explicit(NonZeroU16)}` をsignonと各6serviceへ個別指定。既定Discover。mapper portは既定449、必要時NonZeroU16で明示変更可。通常起動失敗に847x/947x fallbackしない
- `Timeouts` はDuration型でoverall=30秒、DNS/TCP/TLS/handshake各stage=5秒、operation=30秒、close=2秒。各値は非zeroかつ24時間以下。`Deadline` は単調時計の絶対時刻。stage deadline=min(overall, stage開始+duration)、同一frameの部分read/writeで更新しない
- `Client::prepare(config) -> Result<Client, ClientError>` は同期のCA/DNS設定とOS乱数readiness準備。OS RNGへ8byte取得を試し直ちに消去する（初期化待ちはnetwork deadline外）。内部runtime/スレッドを作らない。Clientは設定のみを保持し秘密を保存しない。接続前にcallerがTokio runtime/time/netを有効化する
- `Client::attributes(&self)` は匿名属性取得と正常closeを行い既存AttributesReplyを返す。認証成功の主張には使わない。これはtransportの実consumerと安全な接続診断を兼ねる
- `Client::verify_signon(&self, credentials: Credentials, factor: Option<AdditionalFactor>) -> impl Future<Output=Result<SignonReply,ClientError>>` は接続→属性→signon→終了。replyは既存所有型でDebug非露出。資格情報は所有で受け取り終了/取消時にdrop
- `Client::connect(&self, service: Service, credentials: Credentials, factor: Option<AdditionalFactor>) -> impl Future<Output=Result<Connection,ClientError>>` は匿名属性でpassword level取得→signon close→service seed/start→Connection。password/levelをglobal cacheしない
- `Connection` はClone無し、stream/selected peer/service/StartServiceReply/次correlationを所有。metadataは既存replyへの借用で明示アクセス。`close(self)` は消費型async。Dropは同期socket drop、remote正常終了を保証しない
- crate内 `begin_exchange(&mut self, request_factory, deadline)` はcounterを割当てfactoryでSecretBytesを作る。外部に汎用byte transportを公開せず、後続typed serviceが実consumerになる。`Exchange::next_frame` はbounded SecretBytesを返し、`finish` はserviceが全reply終端を確認した場合だけstreamを戻す。H1ではbootstrapと通常sign-onが実consumerで、未実装business stubを作らない

### エラー/状態
- `ClientError` は固定enum kind、`Phase`（Prepare/Dns/Mapper/Tcp/Tls/Attributes/Seed/Authenticate/Exchange/Close）、`Delivery::{NotSent,PossiblySent,ReplyReceived}`、`ConnectionState::{Closed}`、任意の数値host return codeを保持。Display/Debug/sourceにhost/ユーザー/CA/raw frame/OS/TLS/DNS本文を出さない
- local種類はInvalidConfig/Resolve/Connect/Tls/Timeout/UnexpectedEof/InvalidFrame/CorrelationMismatch/Limit/Allocation/Entropy/UnsupportedCapability/HostRejected/Closed。OSエラーはstd::io::ErrorKindで内部分類し旧Node code文字列を受けない
- ReplyReceivedは当該要求の完全な認証reply/host拒否を解釈したこと。業務操作全体の完了はservice契約が別途決める。PossiblySentは一度でもwriteを試みた時点から（0byteが送られた可能性も保守的に含む）。失敗を未実行/rollbackと表示しない

## 振る舞いの詳細
### 探索と接続
1. prepareはsystem DNS設定を読む（resolver準備の同期時間はnetwork deadline外）。最大name server32、過大設定は拒否。search/domain suffixとhosts fileは使わず、入力DNS名を絶対名として解決する。短縮名の環境依存展開は上位責務。public DNSへの自動fallback無し。IP literalはDNSを省く
2. connect開始でoverall絶対期限。resolver optsはattempts1/cache0/max concurrent2、IPv4/IPv6の返却最大32、scope background最大8、検索suffix展開を行わず、A/AAAAと依存のCNAME深さ8上限（research後にrootがcaching_client::DepthTracker::MAX_QUERY_DEPTHを直読）に閉じる。max_active_requests/num_concurrent_reqsは各2、nameserverはsystem由来のUDP/TCPだけを許す。途中取消でlookupfutureとscopeを共にdropしbackground abort、socket releaseへ収束させる。runtimeがpollすることを前提としOS buffer/固定CPUをhard RTと呼ばない
3. 候補IPへ逐次接続。TCP確立前だけ次IPへ進める。最初に選択したIPをconversationの属性/mapper/serviceで固定し、以後別IPや別セキュリティへ黙って再試行しない。DNS名はTLS名前検証に維持。複数IPは最大32、overall期限共通
4. Discoverは同IPのmapperにASCII名を1回送信し5byteを読む。`+`以外、short、port<1/>65535を拒否。mapperを閉じ、service portへ接続。Explicitはmapperを開かない。TLS時もmapper wireは原典どおり平文、credentialは送らない。service socketだけTLS化しTLS失敗時平文fallback無し
5. TLSでは鎖/名前/時刻を検証、明示Ring provider。outgoing buffer limit64KiB、trusted rootsは準備済み。TLS内部受信buffer/OS bufferはアプリframe予算と別で、全体memory上限とは主張しない

### bootstrap
- verify_signon: 新しいgetrandom 8byte seed→属性要求(0)→H0 decode/RC0/必要server level/password level/8byte server seed確認→H0 substitute→signon要求(1)→reply/corr/RC検査→EndJob/close。返答は所有replyを返す。終了失敗は成功認証と区別してエラーへ保持し、成功したと偽らない
- general: fresh client seed付きの匿名属性要求(0)でRC0/password level/versionを確認→EndJob raw0/close（reply無し）→対象serviceへ別のfresh seed(0)→RC0/server seed確認→substitute→StartService(0)→RC0/metadata確認。以後normal correlationは1からchecked_add。signon認証は通常counterの1だが終了はraw0を使い、general bootstrap後の終了もraw0でcounterを消費しない。u32枯渇時は送信前に閉じ拒否、wrapして旧要求と同番号にしない
- 追加factorはsignon server level>=18、generalは属性versionをsigned i32として0x00070500より大きい、またはseedreply.mfa()==Some(true)の根拠がある場合だけ許す。高bitのraw u32を正の巨大versionへ解釈しない。能力不明をtrueと推測しない。factor要求時の能力不足はcredential送信前に拒否。ユーザー/パスワードのwire化とlevel0..4計算はH0を使用
- ホスト拒否は数値return code保持、socket drop、認証失敗の自動再試行無し。sourceがしているtime seedではなくOS entropyを利用し、取得失敗を拒否する

### frame / 所有 / 取消
- 20byte headerをstackにread_exact、H0 Header::decode_prefixで長さ/予算検査後try_reserveして残りを読む。expected server/correlationを検査。generic transportは業務bodyをLLCPだと仮定しない。bootstrapはH0専用decodeがtemplate/request/CP/RCを確認する
- 1connectionに1exchange、`&mut`による直列化。request factoryは割当て済correlationを使い別counterを作らない。未送信のencoder失敗もconnectionをcloseする保守的契約
- streamをOptionからleaseへ移し、成功完了時だけ戻す。frame途中/timeout/foreign correlation/parse失敗/Dropでstreamを破棄、別replyを無制限queueしない
- 複数replyのExchangeもleaseを所有する。next_frame呼出時さらに一時leaseに移し、futureだけdropしてExchange自体を残した場合でも接続を閉じる。finishは明示的、Exchange Dropは閉じる。deadlineはexchange全体で共通
- closeはhealthyなCentral/Database/CommandにEndJob、他3serviceはsocket closeのみ。Signonは専用EndJob、いずれもraw相関0。返答read無し、write/shutdownはclose期限内。local close結果をremote job終了確認に読み替えない

```mermaid
stateDiagram-v2
    [*] --> Preparing
    Preparing --> Resolving
    Resolving --> Mapping
    Mapping --> Connecting
    Connecting --> Negotiating
    Negotiating --> Ready
    Ready --> Exchanging
    Exchanging --> Ready: service finish
    Ready --> Closing
    Closing --> Closed
    Exchanging --> Closed: error / cancel / drop
    Negotiating --> Closed: error / cancel / drop
    Resolving --> Closed: error / cancel / drop
    Mapping --> Closed: error / cancel / drop
    Connecting --> Closed: error / cancel / drop
```
Explicit port/IPでは対応段階を省略する。図は接続の所有状態で、mapperとserviceの別socketは同時に保持しない。

## ドメイン固有の考慮
- ACSが正典。通常PortMapperとHOD utility fallbackの相違はresearch F3/F7に残し、本設計は通常clientの拒否policyを採用。DDMは446/448と別bootstrap、HOSTCNNも別契約なのでServiceへ仮追加しない
- SecretBytes/Seed/Substitute/owned replyはH0を使う。credentials/factorはbootstrap scope、substitute/送信frameは送信完了後すぐdrop、replyは必要metadataだけ保持。一般Debug/ログに出さない。callerが事前に作ったコピー、OS/TLS内部copyの完全消去は保証しない
- 通常試験は合成数値/loopbackだけ。vendor source・実host識別子・資格情報/seed/raw reply/digestは追跡しない。実機はignore済process入力だけをrootが使用。全service startは接続/終了のみで業務実行しない
- base未使用Node helper削除はD5の範囲に限る。新たなkeepalive互換wrapperは作らない。TCP keepaliveと操作deadlineは別

## エラー処理 / 異常系
- WireLimitsはH0既定32MiB/4096CP/64diagnosticsを上限に利用側が縮小可。最大frame数/aggregateはexchangeごと64/32MiB、超過はclose。リクエストも同じframe上限で送信前検査。健全memoryはinbound/outbound同時2frameを基本とし完全process capとはしない
- DNS task8/返却32/server32/CNAME深さ8、CA256/4MiB、host253、operation24hをhard admission capとする。allocationは可能な境界でtry_reserve、依存のOOM abortまでrecoverableと主張しない
- stageとoverallの短い方でtimeout。計算/検証/fresh seed取得前後にも期限確認、PBKDFはH0の固定10022回で任意work factorを受理しない。async poll停止中の即時期限実行やCPU mid-instruction取消は保証しない
- 取消時に非同期正常closeをspawnしない。所有socket/taskをdropし、未知完了とcloseを明示。Clientを保持しても失敗Connectionは復活しない。上位のみが再接続/再送の可否を判断する

## 検証方針
- port mapper合成source数値を現在workからtests/dataへ単一所有で移す。encoderのASCII/-s/flush不要wire、decoderのcut/lead/signed/rangeを確認。source route重複をNative試験件数に足さない
- loopback TCPでfragment/header limit before body/EOF/foreign server/corr/host RC、write途中/timeout/cancel、応答途中next_frameだけdrop、endjob no ack/correlation枯渇を確認。期限は余裕付きの有界時間/peer EOFとtask/socket数の両方で判定
- 合成CA/leafのTLS loopbackで正常鎖/DNS名/IP/別CA/期限切れ/名前違い/handshake timeout/no plaintext fallbackを両OS確認。fixtureはtest-only固定、実資格情報無し
- seed RNG差替はprivate testだけ、productionはgetrandom。秘密Debug/error非露出とcounter/RAII/frame上限の意味あるmutationを実行し元に戻す
- default/no-default/client feature、fmt/clippy/workspace build/test、Linux/Windows compiled Node-free。probeはbounded stdin schemaから新規APIへ入り安全な数値/boolean receiptだけ出力し、Nodeは通常手順に含めない
- liveはSourceとNative別経路/反復で平文signon、可能な6service start/closeを比較。既存host資産を変更しない。失敗/未確認をreceiptへ分け、実機TLS/macは未確認と記録。UI変更なしだがfeature依存追加の影響を必要起動smokeで確認

## 受け入れ基準との対応
- AC1: 入力はrequirementsの新規利用方針、root直読primary-sources/research F3–F7、source合成port-mapper-observations。Service/CloseService/DDM境界とnative constructor、D5削除で対応する
- AC2: 入力は上位から渡すHost/port/CA/Credentials/factor、loopback peer、ignore済許可host。Client bootstrapとH0を結びTLS/明示平文/host拒否/unsupported factorを分ける
- AC3: 入力はtyped Duration/deadlineとpeerの遅延/切断/fragment、future drop。scope DNS/RAII lease/checked counter/absolute期限/Delivery分類/自動再送無しを通常試験と両OSで確認する
- AC4: 入力は合成不正header/CP/corr/RC/過大設定、秘密canaryとallocation admission。H0予算/try_reserve/fixed error/消去寿命とcloseを検査し、OS/依存内部bufferの保証限界を残す
- AC5: 入力は既存pure H0型と新Client bootstrap/close実consumer。default-off featureとcrate内Exchangeを型/依存走査で確認し、DDM等は後続ownerへ引継ぐ。未実装business APIは公開しない
- AC6: 入力は通常Cargo/compiled binaries/安全probeとrootのlive process入力。両OS結果/反復をsafe receiptに残し起動回帰と親T3手順へ結び、実機TLS/mac未確認を明記する

## F12によるsign-on日付codecの訂正
H0 designのexact7仮定は撤回する（research F12、decisions D35）。CP1106/1107/1108は最低7byteを要求し、year/u16＋month/day/hour/minute/secondのprefix getterを維持する。8byte以上の尾部も同じSecretBytes owner内のrangeで保持し、RawDate::expose()は全payloadを明示借用する。尾部の意味/単位を推測せず、切捨て/自動変換/8byteだけの特例受理を設けない。Debug/Display/non-Serializeは従来の秘匿方針を維持する。0..6byteと重複は引き続き拒否する。7byte受理はSourceで確認した現在のwire規則であり旧API互換処理ではない。
新T8でpure codecの33数値条件とtail保持、3CP全ての短い入力拒否、public verify_signonの8byte reply、両OSとNode無し、意味ある変異を検証してlocal commitする。その後T7の実機/全体検証を再開する。6ACと対象service/認証方式は不変。
