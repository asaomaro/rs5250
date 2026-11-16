# 調査: nativeホストサーバー接続と認証

## 調査の問い
- Q1: port探索/明示port・TLS/平文の実wireとサービス別既定、DDMとの境界は何か
- Q2: signon属性取得/資格検証・一般service seed/start・正常closeの順序と相関は何か
- Q3: TCP/TLS/frame/複数応答と待ち・取消・接続破棄・送信前/完了不明をどこで分けるか
- Q4: runtime/TLS/trust/DNS/乱数のprimary API・固定版feature/MSRV/licenseと両OSでの実現性はどうか
- Q5: pure/I/O境界とH0の実consumer、通常合成試験/安全な実機検証をどう確定するか

## 判明した事実
### F1: 現在はpureコアのみ
現物はauth/error/handshake/limits/secret/wire。client/transport/portmapは存在せず、socket/runtime/TLSの直接依存無し。Header::decode_prefixが20byteで宣言長/上限を検査でき、FrameView::parse_exactは完成frame用、stream再構成は持たない。認証要求は明示correlation/instance0で生成、返答はexpected server/reply/correlationを照合する。根拠: crates/hostserver/src/lib.rs、wire.rs、handshake/request.rs・reply.rs、Cargo.toml。内部棚卸しは別context read-only、一次調査はroot。

### F2: ACS頒布物の実binaryを追加直読した
ACS同梱jt400.jar（SHA256はprimary-sources.json、H0と同じ21.0.6）からPortMapper/AS400PortMapDS/AS400PortMapReplyDS/SocketContainerJSSE/SocketContainerInet/AS400ThreadedServer/AS400NoThreadServer/ClientAccessDataStreamをscratchへ抽出・CFRで展開しrootが該当箇所を開いた。AS400ImplRemoteは既存の同binary展開を再読。固定同版の公開sourceは補助であり、下記F3–F5は実binary側を照合する。原典コード/コメント/展開物をrepoへ入れない。

### F3: portmapperは一般frameではない
AS400PortMapDSはサービス名文字列の各文字を1byteへ変換して直接write/flushする。LL/header/末尾Nullを付けない。AS400PortMapReplyDSはちょうど5byteを受け、先頭43（ASCII+）なら後ろ4byteをBE signed整数として返し、他の先頭を起動失敗にする。5byte未満は切断扱い。Nativeに採るport数値範囲/余剰扱いはdesignで決める。根拠: 同classのconstructor/write/read/getPort。

PortMapper.getServerSocketは探索socketを449へ開き、TLSの時はサービス名に-sを付け、探索後socketを閉じて返されたportへ別接続する。明示overridePort>0は探索を省く。service別default表はFile8473/Print8474/Command8475/DataQueue8472/Database8471/Central8470/Signon8476、TLSは9473/9474/9475/9472/9471/9470/9476、RecordAccessは446/448。通常の未設定serviceはmapperを指定するがRecordAccessは専用port既定。ACSのstatic cache・native IBM i Unix socket・HOSTCNN経路があることとNativeでそれを実装することは別である。

### F4: direct通常serviceは属性取得とservice seed/startを分ける
AS400ImplRemote::signonConnectはSignon socketへ属性要求をraw writeして返答をreadし、version/server level/password level/server seed/factor情報を保持する。ここだけでユーザー資格の検証成功とはしない。signonのdirect経路はそのseed/levelを使いSignonInfoReqをsendAndReceiveし、RC0を確認する。

getConnectionのdirect通常service経路は、password typeが未確定なら属性取得経路を通った後、各service socketへseed交換をraw write/read→RC確認→password substitute計算→StartServer raw write/read→RC確認を行い、その後AS400Server ownerを作る。bootstrap失敗時はsocketを閉じる。HOSTCNN/native最適化/非password方式は別枝。DDMは専用phaseへ分岐し一般seed/startを使わない。根拠: AS400ImplRemote::getConnection/signonConnect/signon。

### F5: 通常相関とclose
AS400NoThreadServer::sendはnewCorrelationIdでAtomicIntegerをincrementしrequestへ設定する。receiveは指定相関の返答を選び、異なる相関をreply queueへ保持できる。単一要求に複数返答を扱えるが、Nativeへ無制限queueを持ち込む根拠ではない。bootstrapのraw writeと通常sendAndReceiveの相関寿命を区別する。

forceDisconnectは先にclosedを立て、read/write失敗が無くDatabase/Command/Central/Signon（および別scope HOSTCNN）ならEndJobをwriteし、その後socketをcloseする。EndJobの応答readをしない。他の一般serviceはsocket closeのみ。根拠: AS400NoThreadServer::send/newCorrelationId/receive/forceDisconnect。相関初期値・EOF/全frame処理・保持制限等は追加確認中。

### F6: runtime/TLS候補の確認済みAPIと未確認
Cargo.lockにはTokio1.54.1、socket2 0.6.5、getrandom0.3.4/0.4.3があるが、hostserverから使っているわけではない。TLS関連package entryは現時点で無い。

[Tokio lookup_host](https://docs.rs/tokio/1.54.1/tokio/net/fn.lookup_host.html)は基本的な名前解決のasync入口、[spawn_blocking](https://docs.rs/tokio/1.54.1/tokio/task/fn.spawn_blocking.html)は開始後にabortできずruntime終了待ちへ影響する。DNS実装と資源の直接確認は進行中で、timeout wrapperだけから処理停止を断定しない。

[tokio-rustls 0.26.6 TlsConnector](https://docs.rs/tokio-rustls/0.26.6/tokio_rustls/client/struct.TlsConnector.html)はasync handshake futureを返し、handshake期限はcallerが設ける。[rustls 0.23.46 ClientConfig](https://docs.rs/rustls/0.23.46/rustls/client/struct.ClientConfig.html)でprovider/root検証を設定できる。採用/feature/provider/trust source/Windows実buildは未確定で、まだ製品依存を追加していない。

[rustls-native-certs 0.8.5](https://docs.rs/rustls-native-certs/0.8.5/rustls_native_certs/fn.load_native_certs.html)はOS storeを読むがSSL_CERT_FILE/DIR指定時はその場所だけを読む。[webpki-roots 1.0.12](https://docs.rs/webpki-roots/1.0.12/webpki_roots/)はMozilla trust rootsの同梱copyで、配布後の更新とOS trustの扱いは同じでない。信頼の既定と明示入力をdesignで分けるための材料であり、現時点でいずれかを採用したという記録ではない。

### F7: 追加の実binary/数値観測
AS400NoThreadServerの相関counter初期値は0で通常初回sendは1、ThreadedServerも0開始だがwrapで0を飛ばす処理を持つ。Nativeの枯渇/非再使用方針はdesignで明示する。ClientAccessDataStream::constructはheader20byteを先に読み、service高byte224を確認して宣言長の本体を確保・読む。Sourceの無制限確保やskipによる回復をNativeの安全根拠にしない。

PortMapper::getSocketConnectionはCFRで当該methodの構造化に失敗したため、固定同版公開sourceを参考にしつつjavap bytecodeも開いた。timeout既定0、SocketPropertiesの明示loginTimeoutとInetSocketAddress→Socket.connectの経路を確認。Sourceが全DNS/TCP/操作を有限deadlineで保証しているとは記さない。SocketContainerJSSEのsetPropertiesにはSSL factoryでsocketを包む処理があるが、このmethodだけからACS全体のhostname検証policyを断定しない。

own ClientPortFactsの2fresh JVM・各2経路でrequest32行/reply52行がbyte一致。サービス名writeは単flush/ASCII bytes、+の後ろBE32はSourceが0/65536/negativeも数値として返す。-等は拒否、短い0..4byteは切断。Nativeは後段socketの有効port範囲を事前検査できるが、Sourceの数値受理とNative成功を混同しない。数値の現行単一ownerは`crates/hostserver/tests/data/port_mapper.json`、来歴はport-mapper-provenance.json、当時の観測はfeasibility-observations.jsonを参照（T2でworkから移動）。

### F8: DNS取消の具体的な候補をscratchで検証した
Tokio1.54.1 src/net/addr.rsのhostname経路はspawn_blocking内でstd::net::ToSocketAddrsを呼ぶ。単にlookup_hostをtimeoutで包んでもOS resolver作業の停止を保証できない。

Hickory0.26.3にはRuntimeProvider/Spawnのcustomizationがあり、Tokio providerの背景taskはJoinSetへ登録する。scratchで独自の有限task scopeと同じnetwork providerを組み合わせ、操作future内のDropで追跡taskをabortする実現性を確認した。Linuxの2fresh processで、所有loopback UDP/TCP peerへの問い合わせ到達後に100ms外部deadline（upstream設定5秒）を発火させ、各1背景taskをabort、UDP socket残0/TCP peer EOFを確認。Node無しPATHで実行、通常製品コードではない。初回.invalid fixtureは特殊名のためqueryを出さず即時終了し除外した。Windows/MSVCでも同じscratchをbuildしてNode無しPATHの2fresh processで同じ結果を確認。TLS config/provider/connectorの型構築とgetrandom取得も両OSで成功したが、対向TLS/証明書検証の合格はまだ主張しない。feasibility-observations.jsonを参照。

この観測は協調的async取消と明示resource ownerの候補であり、runtimeのpoll遅延や同期CPU処理を含むhard realtime保証ではない。task/connection/name-server/探索/保持量の上限、system DNS設定の読み込みとasync照会の分離、library依存の採否をdesignで決める。

### F9: 現在の実機で匿名bootstrapを再観測した
秘密envはNodeのprocess loaderへ渡すだけで読み出さず、下流へhostだけを渡してrootが観測した。ACS HODのSignonServerと独立socketの属性照会を2接続で比較し、効果的password level/MFA情報が一致。厳密な+ mapper応答を必須にした追加経路では、同じ受信frameをRAMからLinux/Windowsのcompiled H0 probeへ渡し、両OSでexpected server/reply/correlationを含むpure decode成功を確認した。NativeのMFA optional値はNoneで、Sourceの既定falseと区別して保持する。source有効能力比較でだけboolへ射影し、製品値は埋めない。

一般serviceの匿名seed交換はFile/Print/Database/DataQueue/Command各2反復と、別batchのCentral2反復で、ACS同梱classと独立socketのmetadataが一致。全6serviceで返答32/template12/RC0/seed8byte、payload/seed/job/digestはRAMのみ。初期2runはIFS Source呼出で失敗し、2回目の安全な診断ではInvocationTargetExceptionまでを確認。原因を採取する前に再発しなくなったため、原因未確定として履歴を残す。wire修正や自動fallbackで直したとは記さない。資格情報/StartService/業務操作/TLSは送っていない。live-anonymous-observations.jsonを参照。

HOD SignonServer::getPortには不十分/負mapper応答時の既定port fallbackがある一方、一般hostserverのJTOpen PortMapperは負応答を起動失敗にする。両方ACS内の別責務である。Native一般clientの探索失敗policyを片方の記憶だけで決めず、designで選ぶ。今回の厳密経路は+応答を実際に確認している。

### F10: system DNS経路とI/O候補の両OS実現性
同じscope付き候補でsystem DNS構成（Unix resolv.conf/Windows registry）を読み、許可済み接続先をNode無しPATHの2fresh processずつで解決できた。返却addressは保存せず件数だけを確認し、scope Drop後のUDP object残0を確認。通常のOS resolver全policy（mDNS/NRPT等）と同等とは主張しない。mock UDP/TCP取消の両OS2反復も、共有helperへ整理後再実行して成功した。feasibility-observations.json。

候補依存とcrypto providerの型構築は両OSでbuild/実行可能。fixed manifestのlicense/MSRVはdependency-candidates.json。現行Rust1.100.0で全候補の記載MSRVを満たす。TLS対向の証明書chain/name/失効/timeout/切断とplain fallback無しは本実装の通常試験で確認し、ユーザー指定の実機は平文だけで実施する。実機TLS/mac実機は未確認のまま残す。Rustls::ConnectionCommon::set_buffer_limitで送信plaintext/TLS bufferの上限を指定でき、既定は64KiB。secretの全OS/依存内部copy消去は保証しない。

### F11: T4で判明したcloseとfactor能力、OS乱数準備の訂正
rootがAS400ImplRemote::signonConnect/signon/getConnection/getAdditionalAuthInfo、NoThread/Threaded::forceDisconnect、AS400EndJobDS/ClientAccessDataStreamを再直読した。forceDisconnectはfresh EndJobを通常sendへ通さず直接writeする。constructorは相関を設定せず、4種の相関accessorとserialized headerは0。2fresh JVMで一致した（現行数値owner: crates/hostserver/tests/data/client_close_correlation.json、来歴t4-source-provenance.json）。Native設計のEndJob1/2は根拠の無い推論でありD21で撤回する。通常sign-on要求の初回1という事実とは別である。

追加factorのgeneral経路は、Sourceのsigned VRMが0x00070500より大きい、またはAAF indicatorがtrueのときだけfactorをgetAdditionalAuthInfoへ含める。8種類のVRM（境界/負値/最大値を含む）×indicator3値×factor有無の48行が2fresh JVMで一致した（現行数値owner: crates/hostserver/tests/data/client_factor_capability.json、来歴t4-source-provenance.json）。raw u32の上位bitをunsignedの大きいversionとして真にしてはならない。AS400StrSvrDS full constructorも直読し、password authScheme0はfactorだけを含め、verification/clientIPの2項はtoken authScheme2だけと確認した。従ってこの2項をpassword wireへ追加する必要は無い。version欠損時のSource getVRM再照会は本観測対象外、Nativeは不足能力をtrueにしない。

getrandom0.4.3のfill/両OSbackendを直読。Linux初回entropy初期化待ちは同期blockingし得るため、callerの同期prepareで8byte readiness確認して捨て、各bootstrapはfresh8byteを用いる方針とする。prepare時間はnetwork deadline外、OS scheduling/同期CPUを強制中断する保証ではない。Linuxの初期化後256byte以下の条件は[Linux manual](https://man7.org/linux/man-pages/man2/getrandom.2.html)、既定backendは[getrandom公式](https://docs.rs/getrandom/0.4.3/getrandom/)、Windows ProcessPrngの公開契約は[Microsoft](https://learn.microsoft.com/en-us/windows/win32/seccng/processprng)を確認した。製品のprepare/RNG接続はT4で実装・検証する。rustix/socket2追加やclock fallbackは採らない。

## 影響範囲
hostserverのI/O feature/transport/client、pure codecの実consumer、Cargo/lock、通常合成client契約試験・両OS手順・上位T3。既存TN5250 pure ownerや完了済みdisplay-inputを変更する予定は無い。

## 実現性 / リスク
DNS/暗号計算/TLS trust初期化を単にasync wrapperへ入れ、取消で裏の処理まで消えたと扱わない。期限・同時保持・接続破棄・作業費用・callerのruntime所有の限界を具体的API/実測で確定する。

## 実装アンカー
- A1: crates/hostserver/src/wire.rs Header::decode_prefix/FrameView::parse_exact/encode_frame — 完成frame検査・生成。stream再構成を複製しない
- A2: crates/hostserver/src/auth/substitute.rs password_substitute — pure計算。client seed/entropy/費用管理は呼出側
- A3: crates/hostserver/src/handshake/request.rs / reply.rs — 型付き要求/所有返答と診断。raw text/secretを汎用errorへ移さない
- A4: crates/hostserver/src/secret.rs / limits.rs / error.rs — 消去ownerとwire予算/固定分類。transport分類と全操作予算は未実装
- A5: client/transport/portmap配置は未特定。詳細research/designで確定する

## 実装時の注意
接続先・資格情報・実seed/frame/digestを追跡しない。envはprocessへ渡すだけで読まない。ACS binary/source/wrapperはscratchのみ、通常Cargo試験はNode/Java/ACS/実機不要。default client feature offという上位architectureの制約を維持する。H0のoptional値を黙って0/許可へ埋めず必要能力を確認する。

## design への申し送り
事実はF1–F10と安全receiptへ整理した。designでは次を明示して凍結する。
- I/Oはclient feature既定off、既存pure ownerを再利用。runtimeをlibrary内で作らずcallerが所有する候補が両OSで成立する
- 探索/明示port/既定portの型、失敗時fallback policy、Signon検証と一般service認証、DDM専用境界を分ける
- operation deadlineと協調的future Drop、DNS背景task/stream/借用・送信phaseの所有、送信前/完了不明/再利用可否を定義する。CPU処理・runtime schedulingまでhard realtimeと呼ばない
- TLS trust source/provider・独自CA/name・buffer上限・検証を弱めない入口、OS設定準備と期限内network operationを区別する
- generic transportはheader/framingの責務に留め、service固有body/LL-CP/多返答完了を推測しない。相関違い/未知frameを無制限queueへ溜めない
- H0 Error/secret/limitsとclient-specific stage・execution state、返答・診断の明示所有/保持上限、取消後closeとcleanup結果を定める
- 旧API/保存/JS値互換を足さず、通常testは合成・ACS/Java/Node不要。Source数値ownerはcoding時に通常test dataへ一本化し、work側はprovenance/hash参照にする
- 全feature組合せ/両OS/compiled Node無し、TLS mock・注入/変異と安全live、公開手順・親T3へのhandoffを意味あるtaskへ分ける。実機認証とTLS/macの成功を現段階で主張しない

## F12: 実機sign-on日付CPは8byteであり、Sourceは7byte prefixだけを読み尾部を許す
- 問い: Sourceの認証が成功する一方、Native verify_signonだけInvalidFrameになる理由は何か
- root観測: T7初回はSource全7操作成功、Nativeはverify_signon失敗/全6general成功。元receiptをt7-live-initial-failure.jsonへ保持。独自loopback透過proxyで新規2接続を観測し、どちらもF004/RC0/correlation1/template4、CP1106/1107/1108のdata length各8だった。本文/日付/seed/identifierはRAMのみで保存せず、numeric構造だけt7-signon-structure.jsonへ残した
- 原典直読: 実ACS同梱SignonInfoRep::getDate/findCPはLLでCPを進め、year@data0..2/month@2/day@3/hour@4/minute@5/second@6を読む。date CPをexact7に制限していない。AS400::validateSignon/connectServiceもrootが現物直読し、Source成功が実password認証を含むことを確認した
- 合成確認: 自作DateWidthFactsを実jarへ当て、CP3種×length0..6/7/8/9/16の33条件を2fresh JVMで反復し一致。孤立CPでは0..6拒否、7/8/9/16受理・prefix成分一致。数値の単一ownerはcrates/hostserver/tests/data/signon_date_widths.json。初期helperのdata_直親誤認によるreflection失敗は観測から除外し、既存hierarchy探索へ直してから2成功runを採用した
- 現状の誤り: handshake/reply.rs::signonが3date CPへwidth(data,7)を要求し、正当な実replyを拒否する。H0 designのexact7という解釈は原典/実機より下位で撤回する
- 未確認: 8byte目以降の意味/単位は確定していない。zero値/予約欄と推測しない。Sourceが読まない尾部を保持する契約はdesignで決める
- 実装アンカー: crates/hostserver/src/handshake/reply.rs::{RawDate,signon,date_1106,date_1107,date_1108}、tests/handshake_reply_contracts.rs::every_known_singleton_rejects_duplicates_and_invalid_width_in_its_own_scope、tests/client_auth.rs::every_password_level_verifies_via_normal_one_and_fresh_endjob_zero
