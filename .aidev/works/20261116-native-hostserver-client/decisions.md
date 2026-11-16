# 決定記録

## D1: 親T3を新規native接続のfull×autonomous workとして進める
- 背景: H0認証コアはab83c00でdeliver済みだが実接続は未実装。ユーザーは確認事項が無ければ全taskを継続するよう指定している
- 決定: 独立workでrequirementsからresearch/design/必要architecture/tasks/coding/test/review/deliverを実施する。通信/認証/取消/秘密が跨るためlightにしない
- 理由 / 代替案: pure計算の合格は実接続を意味しない。runtime/TLSやport探索はprimaryを確認してから選び、旧Node互換を持ち込まない
- 影響: 親T3/全service/親T11は未チェックのまま。Windows GUI保留のdisplay-inputとは独立依存で進め、quietタイミングの回答時はその検証を優先する。途中push無し

## D2: 接続I/Oの不確実性を原典・数値観測・両OS試作で確認してdesignへ進む
- 背景: H0はpureのみで、port探索/実socket/期限・取消/TLS trustの事実が必要だった
- 決定: 原典の直読と2JVMの合成数値、匿名実機の複数経路/反復、Linux/Windowsのscope付きasync DNS/TLS型構築のscratch試作を行い、F1–F10へ根拠を残す。製品コードはまだ追加しない
- 理由 / 代替案: Tokio lookup_hostのtimeoutだけではOS resolver作業を中断できず、閉じたと誤認する設計を避ける。I/Oはpureから切り離し、確認したcapabilityと原典内の別経路のpolicy差をdesignで明示する。未実装serviceをUnsupported固定で公開するstubや旧Node互換を作らない
- 影響: 匿名seed交換の初期失敗は原因未確定、最終全6service2経路2反復一致と分けて保持。TLS実peerは通常試験で、指定実機は平文のみ、実機TLS/macは未確認。依存はscratchでだけ利用し、採否/公開API/予算/構造/分割はこれからdesign/architecture/tasksで承認する

## D3: caller runtime上のasync clientと明示CAによる検証TLSを採用する
- 背景: research F7–F10でTokioのOS blocking DNSでは取消の所有境界を閉じられず、scope付きHickoryは両OSでUDP/TCP資源の終了を確認した。TLS相手検証は要件でありtrust sourceは未決だった
- 決定: optional client featureにTokio/Hickory/rustls/tokio-rustls/getrandomを隔離する。TLS constructorには上位が信頼して渡すDER CA集合を必須とし、名前/鎖/時刻検証を外せる入口を設けない。平文constructorを別に明示する。OS store/env/ネットワークからCAを自動探索しない
- 理由 / 代替案: caller-owned runtimeで組込を妨げず、DNS background taskをscopeが所有する。OS trust loaderや固定Mozilla bundleは本workでは採らない。前者の同期store読込/OS別policy、後者の配布更新policyを低層clientが暗黙に決めず、上位がCAを選ぶ契約で検証を成立させる
- 影響: TLS接続にはCAを渡す必要がある。実機TLSは未確認、通常loopback TLS peerで両OS検証する。resolver/config/CA構築は同期準備としてネットワーク期限とは区別し、hard real-timeとは主張しない

## D4: 接続の単独所有と失敗時closeで取消・完了不明を扱う
- 背景: 原典はbootstrapのraw correlation 0と後続counterを分け、4serviceの終了要求には返答を待たない。複数reply業務の終端は共通層だけでは判定できない
- 決定: ConnectionはCloneせず&mutで直列化する。各await前にstreamをRAII leaseへ移し、成功時のみ戻す。エラー/取消/future dropはcloseする。multi-reply exchangeはcrate内service owner向けに限り、next_frameのfuture dropでもleaseを落とす。書込試行後は保守的にPossiblySent、応答途中はCompletionUnknownとして自動再送しない
- 理由 / 代替案: 接続pool/自動再接続/foreign-correlation queueを持たず、部分応答の接続を再利用しない。業務終端は型付きserviceが宣言し、共通層が最初のreplyを完了と偽らない
- 影響: cancel token不要でもfuture dropで取消できる。callerがfutureをpollしない間や固定CPU/KDF中の即時中断は保証しない。local socket closeとremote job終了確認は別とする

## D5: 未使用の旧Node入力APIを削除してnative errorに置き換える
- 背景: base-support D8は旧API/JS型互換の判断を撤回済みだが、現物base::tcp_keepaliveにはOption<f64>/NaN/原版有効化引数、errorsにはECONNREFUSED等の文字列hint入口が残る。全crates走査で通常consumerは無くsupport_contracts試験だけが利用する
- 決定: tcp_keepalive module/再公開/専用試験とNode文字列socket hint関数/専用試験を削除する。alias/converterを置かない。clientはstd::io::ErrorKindを固定native分類へ写し、raw message/sourceは外へ出さない。OS既定のkeepaliveを本workでは変更しない
- 理由 / 代替案: 未使用APIにnative変換wrapperを重ねる必要はない。別のbase ErrorCode/As400Errorや端末protocol宣言はこの削除対象ではない。TCP keepaliveは操作期限の代わりにならない
- 影響: taskでbaseの通常試験と全workspace参照を確認する。base-supportの当時の試験数は履歴として保ち、本workの最終件数で現行検証を報告する

## D6: design対抗点検と実consumerからの段階実装
- 背景: design doccheck R1は0、rootがDNS絶対名/依存CNAME深さと終了counterを具体化したR2はshould1（general属性専用signon接続の終了counter未指定）だった
- 決定: ~~属性専用接続もnormal counterを持ちEndJobは1、verify_signonはsignon1/EndJob2と明記した~~（D21のACS原典/数値観測で撤回）。匿名Client::attributesを完成した実consumerとして先に実装し、全transportをそれで検証してからcredential経路を追加する。最大2roundに従い再doccheckは増やさず、残件無しとして次工程/正式reviewへ渡す
- 理由 / 代替案: 不完全stubや一時的dead_code許可を置かず、DNS/TLS/frameだけの公開汎用escape hatchも作らない。匿名診断はresearchと同じ有用な実操作で、認証成功とは区別できる
- 影響: designの根拠とACは6/6。境界/async所有/型が複雑でarchitecture発火条件を満たすため次に実施する。上流の公開attributes追加は同じAC2/AC5内で、要件のscopeを変えない

## D7: 実consumerからI/O寿命を閉じる構造を採用する
- 背景: designでpure/I/O feature、DNS task、stream、秘密、correlationのownerを分ける必要が確定した
- 決定: Client設定→scoped resolver/connector→FramedConnection/StreamLease→Exchange→bootstrap→Connectionの方向へ依存を固定する。匿名attributes、signon、service startとcloseを同じframe/lease ownerに通す
- 理由 / 代替案: socketの共有pool/dispatcherやserviceごとのtransport複製を採らない。1所有者/1操作とし、上位のbusiness終端判断を共通frameへ逆流させない
- 影響: 構造点検後に、小さなpure削除/mapperと、完成する匿名consumer、credential consumer、異常系証明、probe/引継ぎの順でタスク化する

## D8: 単一workで7個の検証可能なtaskを直列に実装する
- 背景: architecture doccheck R1は0。匿名接続から認証までを共同で検証する必要があり、未完成consumerの別deliverは適さない
- 決定: 小さな既存API削除/mapperを先行し、匿名client→認証→異常系証明→probe→両OS/live/手順の7taskを各local commitする。subtask分割は採らず、個々に通常試験/独立点検を行う
- 理由 / 代替案: transportを途中で未使用private skeletonにせず、匿名attributesという実consumerと一緒に成立させる。TLSや取消を後でまとめて未検証にするのではなく、T3基本経路・T5追加反証に分ける
- 影響: T7までcoding内で完結し、正式test/review/deliverはその後に別途実施。全体完了まで停止/途中push無し

## D9: T1の削除に現行公開手順を同期する
- 背景: T1の4code filesのtaskcheck R1は0。rootの公開文書走査でbase-support-compatibility.mdが削除APIを現行提供として記載していた（初期task対象外、追加探索1）
- 決定: 同taskの対象へこの公開手順を加え、提供一覧/2APIの説明を削除して現行記録へ結ぶ。過去workの試験記録は改変しない。拡張した全差分をR2で点検する
- 理由 / 代替案: 実装から削除した入口を現行利用手順に残さず、利用者を存在しないAPIへ誘導しない
- 影響: 仕様/AC/依存順は不変、coding unplanned_lookupsは累計1。R1の0をroot発見件数で書き換えない

## D10: portmapper数値の単一ownerとNative port受理範囲
- 背景: rootがT2前にACS同梱AS400PortMapDS/ReplyDS/PortMapperを再度直読。Sourceは+BE32をsigned整数として返し、0/負/>65535もparser段階では返す。サービス名は観測32行とも一致した
- 決定: 合成数値をworkからtests/data/port_mapper.jsonへ移し、workにはhash/来歴だけを残す。Nativeはexact5bytes/+と1..65535を受理し、Sourceの後段socketでの拒否をparser直後へ寄せる。DDM4request行はhandoff観測として残すがNative Targetに加えない
- 理由 / 代替案: 不正portを未定義のsocketへ渡さず、同じfixtureをwork/通常試験で二重管理しない。source32/52行・2経路/2JVMをNative test件数へ加算しない
- 影響: Sourceとの差は意図したnative入力検証で、成功wireの相違ではない。fixtureには合成数値だけが含まれ、vendor表現/実機値/秘密を含まない

## D11: T3の依存API確認とTLS検証の保証範囲
- 背景: rootが固定版rustlsのRootCertStore::add/builder_with_provider/with_root_certificates/set_buffer_limit、tokio-rustls::connect_with、Hickory Resolver/config/RuntimeProvider/Spawnを現物直読した
- 決定: rootの確認済APIを内部authorへ渡し、T3では実使用する4依存をoptional clientへ追加する。乱数getrandomは実consumerが生まれるT4で追加する。TLSはrustlsの名前/鎖/時刻検証、明示Ring、64KiB outgoing capを使う
- 理由 / 代替案: with_root_certificatesは失効CRL/OCSP検査を設定しないと公式sourceに明記されており、保証を広げない。CA構築でmalformedを無視せず、上位が明示したtrust anchorを使う。任意verifier/OS trust/env自動探索は無し
- 影響: 公開手順へ失効照会を行わない範囲を記す。全Cargo/fmt/lock更新はauthorの編集終了後にrootが逐次行う。authorはregistry/原典を読まない

## D12: mapperとservice TCPのstage所有を分離する
- 背景: T3内部authorの保存済productionをrootが事前に読み、mapper交換用timeoutのfuture内に次のservice TCP接続が含まれていることを見つけた。これでは残ったmapper期限がTCPへ掛かり、失敗phaseもMapperへ上書きし得る
- 決定: mapper stageは検証済portを返すところまでとし、mapper socket drop後に別のTCP stage期限で接続する。rootの指摘をauthorへ返し、終了後の通常試験/独立点検で全体を確認する
- 理由 / 代替案: overall期限は共有するが、stage間の残時間やエラーを別段階に帰属させない。動的なTCP黒穴測定はこの時点では未実施で、code読解と通常loopback観点を混同しない
- 影響: design内のstage契約に戻す修正でscopeは増やさない。これはroot事前点検でありtaskcheck findingsへ足さない

## D13: T3の初期両OS試験と、期限・送信状態の反証を追加する
- 背景: rootの最初のcheckはUDP inherent methodとDnsUdpSocket traitの同名解決でcompile失敗し、UFCSへ修正して成功した。初期Linux/Windows各66試験/9compiled Node-free binariesは成功。rootがDNSのtimeout経路、overall対stage期限、write開始前後の状態を追加点検した
- 決定: DNS実UDP/TCPのsuccess/Dropに期限超過も追加、公開TCP試験でoverall100msがstage2秒を制限することをpeerの解放期限で確認する。送信future未pollとwrite試行済みを区別するflagでDeliveryを補正し、実TCP backpressureのpartial write試験を追加する。CA枚数の境界は有効な同一root256/257枚で隔離する
- 理由 / 代替案: mapper/TLS/部分応答だけの試験でoverallや送信状態が証明されたとは扱わない。close後のローカルOptionだけでなく実peer EOF/残socket数と不確実な送信状態を確認する
- 影響: 現在の追加試験は13（Rust test数、分岐/replayは加算無し）。最終的な両OS確認/反証はこの変更後に実行する。author追加API照会2件をunplanned_lookupsへ加え累計3とする。freeze後author編集無しも確認した

## D14: Windowsで成立しなかったbackpressure条件を作り直す
- 背景: T3追加partial-write試験はLinuxで成立したがWindowsでは32MiBのwriteが完了し、unit9pass/1fail（unexpected complete write）になった。通常bufferで部分送信になるという試験側の前提が誤っていた
- 決定: rootがTokio1.54.1 TcpSocket::set_send_buffer_size/set_recv_buffer_size/getter/bind/listenを直読し、試験の両端をconnect前に4KiB要求で設定、実値がframeより小さいことを確認する。peerは最初の1byteを観測してから残りを読まず待ち、取消後にdrainする
- 理由 / 代替案: Windowsの実測をLinuxの類推で上書きしない。送信完了をPossiblySent timeoutへ偽装せず、fault条件自体を作り直して確かめる。追加依存/製品socket設定の変更は不要
- 影響: 初期失敗をsafe receiptに保持。通常default socketで常にbackpressureが生じるとは主張しない。修正条件はこれから両OSで再検証し、必要な反証も再実施する

## D15: 実測で反証されたD14のOS backpressure方針を撤回し、故障注入を明示する
- 背景: D14の両端buffer設定後もWindowsは32MiB writeを完了し、同じunexpected complete writeでunit9pass/1failとなった。OSのbuffer機構の原因は未確認。設定成功とwrite停滞を同一視できない
- 決定: ~~D14の実socket buffer調整で両OSの部分writeを作る方針~~を撤回する。test-only Stream::WriteStallは実TcpStreamへ8byteまでwriteした後だけPendingを返し、共通frame/lease経路がtimeout/PossiblySent/実peer EOFになることを確認する。productionではcompileしない
- 理由 / 代替案: 故障注入が作る経路を実OSの通常挙動と偽らない（measurement-sanity）。通常TCP/TLS/期限/取消の実socket試験は別に維持する。より大きな無制限frameを送ってOS bufferを埋める方法は採らない
- 影響: fixture初期失敗2回をsafe receiptへ保持。試験の32MiB確保/Socket option操作は撤去し追加依存無し。OS由来partial writeのWindows実観測は未確認、注入partial writeとsocket寿命は両OSでこれから検証する。意味あるmutationを新条件で再実施する

## D16: 故障注入とnative検証を分けてT3の点検へ進む
- 背景: D15の8byte故障注入でLinux/Windowsの全67試験と同9compiled Node-free実行が成功した。通常native TCP/TLS試験も保持し、最終11mutationは全runtime検出/復元した
- 決定: t3-verificationへfeature別・OS別・replay別の母集団とsource hashを保存し、R1 mutation/初期Windows失敗は歴史として別保持する。pure normal dependency treeにI/O依存が無いことも確認する
- 理由 / 代替案: 旧fixtureでのLinux partial writeと両OSの注入partial writeを同じ事実にしない。native実機認証/TLS/macや後続service完成をこの試験から推測しない
- 影響: T3実装の独立点検へ進む。socket2/Tokio socket/Mio Windowsの予定外調査3を加えcoding unplanned_lookups累計6。sourceは以後点検結果を受けるまでfreezeする

## D17: T3点検のstage-decode期限指摘を修正する
- 背景: taskcheck R1 should1。frame受信はhandshake期限内でも、同期decode後はoverallだけを確認していたため短いstage期限を越えた成功を受け入れ得た
- 決定: 一度作ったhandshake絶対期限を受信とchecked_decodeへ渡し、H0 decodeの前後に同じ期限を確認する。同期処理を強制中断するとは言わず、帰ってきた後の期限超過を成功として返さない
- 理由 / 代替案: Tokio timeoutだけでは非yieldの同期処理後の期限を検査できない。private checked_decodeは実consumerが利用し、制御したdecoder遅延でpost-guardを検証する
- 影響: raw replyは期限超過でdrop、exchange/socketも失敗経路でdrop。追加の1試験とguard除去変異、両OS/Node-free再実行後R2点検する。追加探索は無し、累計6

## D18: DNSのsticky task上限を最終結果にも反映する
- 背景: R1修正後のroot内部確認で、lookup枝がErrならmap_err?で先にResolveを返し、その後のlimited検査へ到達しないことを確認した。task上限が同時に立っていれば上限拒否の分類を失い得る
- 決定: LookupScope::finishでclosedへの遷移・abort・sticky limit読取を同じlock内で確定し、limitが立っていた場合は依存のResolve等よりLimitを優先する。Dropも同じidempotent closeを使う
- 理由 / 代替案: selectのどちらの枝が完了したかで資源上限の拒否分類を変えない。直接の上限試験は実pending tasksを8つ持ち、上限到達後のResolve結果がLimitになることとtask消滅を確認する
- 影響: 新しい公開API/依存/試験件数は増やさない。guardを除いた変異とscope両OS試験で再確認する。root発見なのでtaskcheck指摘件数へ足さず、追加探索は無し

## D19: T3点検R2のTLS期限を共通wait ownerで修正する
- 背景: taskcheck R2 should1。TLS最終pollの同期検証がstage期限を越えてReady(Ok)になるとtimeout_atだけでは成功を返し得た。R1のH0 decode guardと同じ非yield問題が共通waitにも残っていた
- 決定: Deadline::runはtimeout_atから成功値を得た後も同じ絶対期限を確認し、超過なら所有結果をdropしてTimeoutを返す。TLS/TCP/frame等の利用側へ同じ契約を適用し、実TcpStreamを遅れて返す制御futureで破棄/peer EOFを回帰検証する
- 理由 / 代替案: TLSだけに局所guardを重ねず、共通ownerの成功返却で期限を閉じる。同期CPUを中断する主張はしない。送信のattempt flagはTimeoutのDeliveryを適切に補正する
- 影響: 1試験追加とpost-success guard除去変異、両OS/Node-freeを再確認する。taskcheckは上限2roundへ達したためR3を起動せず、対応と証拠を正式60reviewへ引継ぐ。追加探索無し累計6

## D20: T3の2指摘修正を検証しlocal commitして次taskへ進む
- 背景: R1/R2各should1を修正し、Linux/Windows各69試験と同9compiled Node-freeが成功した。14mutationはLinuxで全runtime検出/復元、pure feature offも54試験/I/O通常依存無しで成功
- 決定: 上限に従いtaskcheck R3を起動せず、指摘・修正・実証を正式reviewへ渡す。T3をlocal commitしcleanを確認してT4認証へ進む
- 理由 / 代替案: 指摘0と偽らず2指摘を履歴に残す。正式test/reviewは未実施で、task通過をwork/移行全体の完了へ広げない
- 影響: T3は匿名loopback consumerまで。credential/service auth、実機Native I/O/TLS/mac、後続businessは未確認。途中push無し、追加探索累計6

## D21: 新しい原典事実によりclose連番とfactor能力の設計を撤回する
- 背景: T4のroot直読でNoThread/Threaded forceDisconnectはfresh EndJobを直接writeしnormal sendを使わないと確認。AS400EndJobDS/ClientAccessDataStreamと2fresh JVM×4種で相関0を確認した。D6のEndJob1/2は誤り。さらにgetAdditionalAuthInfoはVRM>0x00070500または明示AAF=trueでfactorを許し、2JVM×24条件も一致した
- 決定: D6の終了連番判断を撤回しcloseはraw0へ訂正する。general factor能力は確認済みversionまたはseed indicatorから導出し、未知をtrueにしない。H0 password authScheme0はfactorのみをwireへ含め、verification/clientIPはtoken2だけのため今回追加しない。上流research/design/architecture/tasksをCLIで再開・再承認してからT4実装へ戻る
- 理由 / 代替案: ACS原典/観測が過去decisionと自己生成peer試験より上位。T3の通過をACS closeの証明に使わない。H0 encode_closeのcaller明示相関codecは正しく、誤りはclient ownerの選択にあった
- 影響: T1–T3既存commitを改変せずT4で訂正する。tasks T4の対象へtransport/config/Cargo（peer固定・OS entropy準備）と既存匿名試験を明示し、初期アンカー不足として追加探索+1、累計7。通常counterは業務/sign-on要求用に保持。署名能力の古い仮定は最新specから除く

## D22: OS乱数のreadinessを同期prepareへ含める
- 背景: rootがgetrandom0.4.3 API/両OSbackendと公式docs、Linux getrandom(2)、Microsoft ProcessPrngを直読。初期化前のLinux乱数待ちは同期でblocking可能、初期化済みurandomの8byteは保証対象。既存scratchの8byte取得は両OS成功している
- 決定: Client::prepareで8byteのOS乱数準備確認を行い直ちに消去し、clientにseedをcacheしない。同期準備はネットワークdeadline外で初期化待ちを含み得ると明記する。各bootstrapはfresh getrandom8byteを取得し前後でdeadlineを確認、失敗はEntropy。時刻seed/弱いfallback/放置thread無し
- 理由 / 代替案: 初回OS RNG待ちをcancel可能なasync待機と偽らない。preparedの通常8byte取得と限定CPU/OS schedulingもhard realtimeとは呼ばない。新しいrustix/socket2依存は採らない。client featureだけに既確認getrandomを追加する
- 影響: prepareのdoc/正常試験・失敗注入をT4で更新する。未準備OSの強制中断やmac実機を保証せず、Windows/Linuxのdefault backendが対象。資料URLと条件はresearch F11に記録する

## D23: F11でsource既知の能力とprepareの境界を確定する
- 背景: factor probeの最初の24条件をsigned境界まで48条件へ拡張し2JVM一致。verification/clientIPはpasswordではemitされないこともfull constructorで確認した
- 決定: general factorはsigned VRM>7.5.0または明示indicator trueの根拠で許可し、未対応/不明で提供されたfactorは黙って落とさず拒否する。EndJobは0、seed/startは0、通常signonは1。RNG8byte readinessは同期prepareに置く
- 理由 / 代替案: version falseとindicator trueのOR、high-bit rawをJava signed比較へ戻す手順はSourceの確認事実。token限定2項は追加しない。Root ClassNotFoundの初回helperは除外し、正しいsecurity.auth packageで取得した48条件だけを根拠にする
- 影響: research再承認後、design/architecture/tasksを再承認する。T1–T3履歴は残しT4でcode/試験のcloseを訂正。累計追加探索7、両OS/実機のT4/T7確認は未完了

## D24: 訂正した仕様で通常認証と終了を別の相関寿命へ分ける
- 背景: research F11の相関0とfactor条件が確定し、getConnectionのpassword属性経路もclient seed付きだった
- 決定: sign-on通常要求1と業務counterは維持し、EndJobはcounterから独立したraw0とする。general属性にもfresh seedを付け、service seedとは再利用しない。公開の資格情報無しattributes診断はseed無しを許す既存pure codec consumerとして維持する
- 理由 / 代替案: Sourceのnormal password経路へ寄せ、匿名診断を認証済みと偽らない。閉じるために通常counterの残りを要求しない。checked_decode/Deadline post-check等の修正は維持する
- 影響: design再承認後、architecture/tasksを同じ仕様へ同期する。過去T3の仮EndJob1/試験成功は旧条件の履歴で、T4のSource0数値と両OS試験で置き換える

## D25: 再designの点検上限を守り、構造/タスクと正式reviewへ引継ぐ
- 背景: F11を反映したdesignのdoccheck startはCLIが2/2上限でexit4となった。上限を設定変更して増やさない
- 決定: rootが全6AC/入力/新旧close記述の内部整合を確認しdesignを再承認する。新しいraw0/factor signed条件/prepare readinessは原典数値へ結び、architecture/tasksの残り各1roundと正式reviewへ渡す
- 理由 / 代替案: protocol-checkの上限時分岐に従い、未実施の独立design点検を0件として捏造しない。未解決のユーザー判断は無く、原典事実の訂正を自律実行する
- 影響: designの今回の追加doccheckは未実施、以前のR1/R2履歴は維持。コード変更はまだT4未着手。architecture/tasksの再承認後にcoding再開する

## D26: 訂正後も7taskの段階commitを維持する
- 背景: architecture再点検R2は0。F11は既存T4の認証/終了責務に属し、独立した新規workへ切る理由は無い
- 決定: T4の対象にpeer固定のtransport、RNG準備のconfig/Cargo、旧匿名試験の相関訂正、数値fixture単一owner化を明示する。依存とACは変えず7task構成を維持する
- 理由 / 代替案: 誤った終了1を別未処理backlogへ隠さず、最初のclient-auth実consumerのtaskで直す。既存commitは書換えない
- 影響: tasks再点検/strict/再承認後、上流訂正をlocal checkpointしてclean確認しT4へ進む。coding追加探索累計7

## D27: 選択peerは明示accessorだけに公開する
- 背景: T4 Connectionがselected peerを所有し、authorからunused fieldを作らずcallerが調べる用途の確認があった
- 決定: service()とpeer_ip()->IpAddrを安全な型付き識別情報の明示accessorとして提供する。Debug/Display/errorや自動Serializeへは出さない（Serializeを実装しない）。実closeのためだけの冗長なpeer再照合は追加しない
- 理由 / 代替案: DNSから実際に選んだ接続先を利用側が能動的に診断できる。既存designのselected-peer所有の範囲であり、未実装business操作や旧API互換入口ではない
- 影響: 公開手順/通常試験でexplicit exposureとimplicit redactionを区別する。数値fixtureはtests/dataへ移しworkのt4-source-provenanceへ単一owner/hashを残した。追加探索無し累計7

## D28: T4の認証consumerと原典で訂正した終了規則を両OSで検証する
- 背景: sign-on/全6serviceの認証、fresh乱数、peer固定、raw0終了を実装した。内部authorのpeer accessor照会1件を予定外探索へ保守的に加算し累計8とする
- 決定: F11の数値をtests/dataの単一ownerへ移し、元workには来歴/hashだけを保持する。公開loopback8/private4の追加で全81試験、pure54試験。Windowsの同81試験とNode無しreplayは成功した。Sourceの48条件/4終了行は試験件数へ加算しない
- 理由 / 代替案: KDFで初めて判明するDES非適合passwordはローカルInvalidConfig/Authenticate/NotSentとし、受信InvalidFrameへ混同しない。秘密はsend完了後、reply待機前にdropする。getrandom readinessは同期prepareで消去し、接続seedとして使い回さない
- 影響: T4固有の12変異は全てcompile後のruntime失敗で検出しbyte復元した。実機認証はT7、通常試験は合成loopbackだけ。正式test/reviewは未実施

## D29: 反証試験の準備で構造説明を実際の所有型へ同期する
- 背景: rootがT5のmulti-reply/counter試験を準備する際、architectureの古いhealthy flag/StreamLease型表記が残っていると確認した。実装はT3からOptionと局所所有による同じ寿命規則である
- 決定: architectureを現物のbegin局所stream→Exchange→next_frame局所streamと明示finishへ同期し、別flagの存在という誤った事実主張を削除する。API/要件/所有規則は変わらない
- 理由 / 代替案: 存在しない型/flagを追加して文書へ合わせず、Some/None単一の真実を保つ。上流doccheckは2round済みのため追加せず、正式reviewへ渡す
- 影響: 文書の予定外照合1を加えcoding累計9。T5でconsumerを通した反証試験を追加し、既存T3/T4試験は追加coverageとして数えない

## D30: T5は既存規則を変えず、実consumer経由の異常系を反証する
- 背景: T3/T4で部分write注入・DNS cap・CA count・予算境界は確認済みだが、多返答の成功後再利用やcounter枯渇、期限切れTLS、認証中断のconsumer確認が残っていた
- 決定: private6/public2の8試験を追加し、Linux/Windows各89試験とWindows Node無しreplayが成功した。追加試験向け6変異は全てcompile後runtime検出、byte復元した。T5 R1独立点検は指摘0
- 理由 / 代替案: aggregateは事前課金したBudgetと実socketのheaderで次body前の拒否を確かめ、32MiB payloadを実送受信したとは主張しない。64frameまでは実受信し65番目headerだけで拒否する。TLS期限切れは既存の独自合成fixtureを使う
- 影響: 本体の規則/API変更無し。T3/T4の同一試験や変異と累計unique coverageを水増ししない。認証中断後のpeer EOF/有限時間retry無しを確認、remote業務完了/実機TLS/macは未確認のまま

## D31: T6 probeは新規stdin契約で事前検証を済ませてから接続する
- 背景: liveへ渡せるcompiled native consumerが必要だが、通常clientにenv/旧設定探索や秘密出力を加えたくない
- 決定: required-features=clientのexampleとして作り、stdin1MiB/64操作/出力64KiBの閉じた新規schemaを使う。全操作の構文・型・資格情報・設定を先に検証し、後半の不正で前半だけネットワーク操作される経路を作らない。user/password等は消去所有された数値配列から変換し、raw error/host/seed/job本文/digestを出さない
- 理由 / 代替案: 検証器自身がTokio current_thread runtimeを所有して明示的にclientへ渡す。rootは固定Tokio1.54.1のBuilder::new_current_thread/enable_all/buildとRuntime::block_onを現物で確認した。libraryにruntimeを隠して作らせない
- 影響: このAPI追加照合1を数えcoding累計10。exampleはdefault/pure testから除外し、client機能の検証前に事前buildする。実機資格情報はT7のprocess入力だけで扱い、通常試験は合成loopbackのみ

## D32: probe schemaを閉じた型付きconfig/operationsとして定める
- 背景: T6の事前検証と秘密所有を、曖昧な任意JSONや文字列password無しで具体化する必要がある
- 決定: topはversion=1/config/operations。configはhostのASCII byte配列、security plaintext|tls、必須ca配列、任意ports/timeout_ms。portsはsignon/6service/mapperの非零u16、欠落は探索/mapper449。timeout_msは1..30000、欠落はClient既定。operationsはattributes、verify_signon、connectの閉じた3種。後2種はuser/passwordのUTF16整数配列と任意factor、connectは閉じた6service名を持つ
- 理由 / 代替案: optionalは欠落だけでnull拒否。全objectで重複/未知field拒否、unsigned eventだけ受理しfloat/signed/-0を通さない。64操作中credential操作は最大16。plaintextはca=[]だけ、TLSは非空の明示CA。全構文/設定/資格情報の検査後にのみruntime/prepare/ネットワークへ進む
- 影響: schema不正はfixed invalid_request/exit2、通信/API/prepare環境失敗はsafe分類/exit1、local I/Oはstderr定数/exit3。各kind最大receiptをCountで事前計数・予約し、後続出力上限による副作用の先行を避ける。全結果は安全enum/数値/boolだけで64KiB以内。通常試験はloopbackだけ。出力はversion/results、失敗はkind/error/phase/delivery/closedと任意RC（出力null可）。prepare失敗はprepare_failed/failure、空操作は全入力検証後empty成功でprepare不要。connect成功は正常closeまで待ち、close失敗を成功へ隠さない

## D33: T6の平文/TLS入力を独立した組み合わせで確認する
- 背景: rootの初期Linux実行は98試験/pure54/clippy/workspace check成功。追加root読解でprobeの平文＋有効CA、TLS＋空/不正CAという入力契約の個別確認を厚くする必要を認めた
- 決定: 既存strict入力試験へsecurity/CAの組み合わせを追加する。平文のCA無視、TLSの暗黙trust、unknown/null securityを拒否することを、正常TLS成功とは別に確認する
- 理由 / 代替案: CA不正の失敗だけを平文/TLS選択の証明にせず、正常なCAを渡した平文要求も拒否する。新規Rust testの件数を増やしたとは扱わない
- 影響: probe本体/契約変更無し。これから最終両OS確認・変異・独立点検を行う。予定外一次照会は無い

## D34: T6を両OSのcompiled実consumerと反証で確認する
- 背景: probe本体、6blackbox/3private追加試験、公開schema初稿を実装し、rootのCA組合せを同期した
- 決定: 最終Linux/Windows各98試験、同13 compiled成果物のNode無しreplay、pure54、fmt/clippy/workspace checkを確認した。8変異は全runtime検出/byte復元/元example再build。独立T6 R1は指摘0
- 理由 / 代替案: 各OSのreplayは同じ試験の再実行で追加coverageとして加算しない。schema上限は独立したliteral境界で検査し、正常loopback consumer・型拒否・host拒否/timeout・TLSを区別する
- 影響: 実機認証はまだ未確認でT7へ進む。通常試験はACS/Java/Node/外部hostを使わず、公開docのT6実施状態を更新した。正式test/review/deliverは別に行う

## D35: T7実機で覆ったH0の日付exact7仮定を撤回する
- 背景: 原典認証成功とNative全6service成功に対し、単独signonはInvalidFrame。F12の2接続観測で日付3CPが8byte、Source直読/2JVM33合成条件で7byte以上のprefix読取と確定した。T3/T4の修正箇所には由来せず、H0の以前からのexact7検証が原因である
- 決定: ~~H0のdate CPはexact7byte~~を撤回し、最低7byteのprefixと未知尾部を所有したまま保持するnative契約へ訂正する。新規RawDate::exposeは全payloadを明示借用し、既存component getterは先頭7byteだけ読む。Debug/Displayはredactedのまま。尾部の意味は未確認
- 理由 / 代替案: 実replyの末尾1byteを切り捨てたり、8byteだけを特例受理しない。Sourceがprefixだけ読む事実へ合わせ、安全なCP領域内の最低長検査を維持する。旧形式互換/初回移行ではなく、現行hostが返す正当wireの受理である
- 影響: research/design/architecture/tasksへ差し戻す。新T8をT6後/T7完了前に追加し、pure codec/公開consumer/両OS/変異/独立点検/local commitを先に完了する。H0の誤った現行事実主張を取り消し線で同期、過去試験数/完了は履歴として保存する。予定外core探索1を加えcoding累計11。最初の失敗を成功で上書きしない

## D36: F12再承認では消費済み上流点検枠を増やさず正式reviewへ渡す
- 背景: design/architecture/tasksのdoccheckは各2roundを既に実施済み。F12に対する再startはCLI exit4となる
- 決定: protocol-checkの上限fallbackに従い追加の委譲/架空0件記録を作らず、rootの内部一貫性/6AC coverage確認で再承認する。33数値条件/2実観測の事実を根拠に最小のcodec訂正T8を追加する
- 理由 / 代替案: 上流round上限を変更せず、T8の独立taskcheckと正式reviewで新規則全体を点検する。疑問は尾部意味が未確認である点に限り、情報を保持して推測を避ける
- 影響: coding差し戻し2回目、旧修正由来ではないH0仮定を訂正する。未完了のT7を成功扱いせずT8後へ依存させ、計画8task/6ACとなる

## D37: T8を最小長・尾部保持・実consumerの回帰で確定する
- 背景: 実機で判明した8byte日付とSourceのprefix規則に合わせ、3date CPの受理条件を訂正した
- 決定: Linux/Windows各99試験と同13 compiled成果物のNode無しreplay、pure55、fmt/clippy/workspace checkを確認。新規Rust試験は1件で33数値条件を消費し、既存全5level公開signon試験へ3CPの8byteを組み込んだ。6変異は全runtime検出/byte復元。T8 R1独立点検は指摘0
- 理由 / 代替案: 33fixture行と2freshJVM/2実接続は観測条件で、試験数へ足さない。元owner内のpointer一致でtail copy/切捨てを避け、redacted表示を維持した。尾部の意味は未確認のまま
- 影響: T8をlocal commitしてからT7へ戻り、Source/Linux/Windowsの実機2反復と全workspace/起動検証を再実施する。T7の初期失敗と修正前workspace合格は歴史として保持し、最終実機成功へ置換しない

## D38: T7の修正後検証を全体行列と実機3経路2反復で確定する
- 背景: T8を3399fcfでcommit/clean確認後、T7へ戻った。修正前の実機失敗/2proxy観測/初期workspace合格は別receiptで履歴を保持した
- 決定: 全workspace default/clientはLinux480/524、Windows479/523、両OShost no-default55が成功。client行列の同55成果物をNode無しPATHで再実行し同じ件数。Node/npm/npx無しPATH＋新targetでhostserver client examplesを両OSでcold build成功。通常CargoにACS/Java/Node/実機を使わない
- 理由 / 代替案: rootがACS同梱JTOpenのvalidateSignon/connectService、Native Linux/Windowsを各2反復し、単独signon＋全6service認証/start/正常local closeが全成功。これはavailability/正常local終了の一致でraw wire同一性やremote job終了ackではない。秘密/実本文/seed/date/digestはRAMのみ、receiptは閉じたbool/分類だけ
- 影響: Linux専用Xvfbのaidev smoke（launcher5、SCS4case85step/7fonts）とWindows launcher5/helper checksが成功。Windows初回はrootのExecutionPolicy引数不足、次は未設定LASTEXITCODEによるhelperだけでの早期終了でlauncher未実行だったため成功へ数えず、process限定の手順指定と別process実行に直し5結果を検査した。OS policy変更無し。GUIのclipboard/実印刷/IME/host UI、実機TLS/mac、date尾部意味は未確認
- 補足: Source public validateSignon/connectServiceの追加照合1を保守的に予定外探索へ数えcoding累計12。T7ではREADME/AGENTS/公開client手順とpure guideを現行の任意I/O境界へ同期し、親T3のチェックは正式deliver後だけ行う。T7 taskcheck/正式test/reviewはこれから実施する

## D39: 正式test/reviewを実装taskの検証と分けて通す
- 背景: 各task/crossは点検済みだが、正式な6ACの判定と5観点reviewが必要だった
- 決定: T7の全source SHA一致で直前の両OS行列を正式testへ採用し、required smokeをtest start後に再実行した。passed1047はLinux524＋Windows523の実行回数だけで、replay/default/pure/liveを加算しない。6ACを全passとし制約をtest-result.mdへ列挙した
- 理由 / 代替案: 任意client probeを既定smokeCommandsへ足すとdefault検証へclient buildを強制するため、明示featureのblackbox/両OS/実機で起動・終了を確認する方針をtest-resultへ明記した。自動runnerのignore0と実機TLS/mac等の未確認を混同しない
- 影響: rootの要件/価値/正確性/規約/保守性点検と別context2体の正式R1補助はいずれも指摘0。T3解消済み2shouldは再計上しない。coverage6/6 gap0、複雑度によりwalkthroughを作成してdeliverへ進む

## D40: ユーザー指定のローカル着地と親T3同期を行って次へ続ける
- 背景: remoteは未設定、local既定branchも存在せずfeature/native-server-foundationだけである。既定branch比較は取得できず、その検査を省いた。tracker none/backlog刻印無し/backlog directory無し。すべての実装taskは本branchへ段階commit済みである
- 決定: 当workは正式review済みのlocal deliverとして記録/親T3/handoffを同じcommitへ含める。途中push/PR/自動mergeは行わず、ユーザーの全体完了時のまとめpush方針を維持する。統合先への反映済みとは推測しない
- 理由 / 代替案: タスクcommitを既着地のpost-factと扱って規模0にせず、work開始前24a4fd0を基点として全実装taskをまとめた最終差分を測る。各taskでdeliver規模は計上していない。userの継続指示がskillのPR作成/停止既定より優先する
- 影響: 8taskとformal test/reviewを完了したH1の親T3だけをチェックする。native-hostserver親workと全体T11は未完了のまま。local commit/clean確認後、次の先頭未完了T4 native-hostserver-programを独立full×autonomousで開始する
