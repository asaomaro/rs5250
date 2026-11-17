# 決定記録

## D1: 全consumerの検証probeは閉じたscenarioで提供する
- 背景: 親tasks T5は新規hostserver_program_probeとblackbox/横断失敗/公開手順を凍結している。既存の低位APIは任意program/commandを扱えるが、検証で任意の業務を実行する必要はない
- 決定: readonly（現在job/標準getter/標準定義/存在検査）と明示own-QTEMP queueのscenarioを分け、全consumerを既存CommandClientから通す。自由なcommand/target/旧JS値/任意XMLの診断口を増やさない。比較はRAM内だけ、receiptは固定分類/数値/boolに閉じる
- 理由 / 代替案: 任意操作DSLを先に作る案は検証より広い公開契約と認可/秘密表面を作る。旧形式JSON wrapperも新規native製品の方針に反する。低位Rust APIの能力は既に子01〜04で提供し、上位HTTP/MCP/UIは後続で個別に設計する
- 影響: 子tasksは6直列に分解し再分割しない。共通化は既存native例の有界admission/stdioだけで、認証/bootstrap/wire ownerは既存libraryを使う。実機/Source/Cargo/OS/変異/工程はroot所有を継続する

## D2: 子05の通常検証と親の結合検証を分ける
- 決定: 子05はcompiled helper/blackbox/合成childと公開手順を単独で検証する。安全live、Source/Linux/Windowsの別経路2fresh反復、全workspace/Windows launcher/GUIは親統合testで実行する。各子test-resultの未検証の穴を親確認表へ渡し、通常成功で実機の空欄を埋めない
- 安全条件: queueはQTEMPだけで事前不在と作成成功を条件に削除し、破損/取消時はremote完了不明を保持する。実資格情報/識別子/payload/digestを追跡せず、通常CargoはNode/Java/ACS/liveを使わない。明示local secret入力は実行プロセス内だけで受け、内容をagentの出力へ出さない

## D3: 共通failure最大予約は後続command phaseも含む
- 背景: T1共通化後、rootはmaximum_failureのphaseがauthenticateに固定されていることを実読した。既存H1 probeの範囲より、共有helperのphase_nameは既にcommand_attributesも返せる。rootが全14Kind/16Phase/3Deliveryの現在集合を数値上限host RCで組み合わせる独立oracleを追加すると、exact1の行動失敗になった
- 決定: 最大failure receiptは最長の現在labelであるcommand_attributesを使う。通常出力は変えず、I/O前の保守的な予約を共有consumerへ広げる。new probeで足りなくなってから送信後にlocal output failureを返す案は採らない
- 影響: commentはこのD3を参照する。共通化は既存native検証の責務だけで、library/auth/transportや旧Node互換を追加しない。root発見を独立taskcheckの件数へ混ぜず、補正前redと復元後のOS検証を別に記録する。T1の現在アンカー内の調査なので追加探索0

## D4: T1の抽出はnative例支援に閉じ、compiled mainも毎回検証する
- 決定: Configurationのclosed field/ports/CA/timeouts、strict unsigned/Sensitive/UTF16とowned credential admission、stdio/Count/encode/reserve、固定client failure分類をexamples/support/mod.rsへ移す。operation/request schema/runtime/evaluateは元probeに残し、pub(super)以外の公開API/認証/bootstrap/transportを追加しない。旧Node互換の維持ではなく既存native境界の共有である
- 検証方針: author3unit＋rootの全failure最大1unit/escaped duplicateとfloat UTF16の2blackboxが新規6関数。既存probe6blackbox/3unitも維持する。floating値は65/85へ変換すればvalid ASCIIとなり、不正surrogate/NULの別拒否へ隠れない。escaped keyはdecode後の同じmemberとして拒否し、先行attributesのloopback接続も起こさない
- 反証: 11種類はsemantic重複、float coercion、stdin lookahead、serializer上限、encode後alloc、reserve上限、flush、plaintext trust roots、timeout上限、Sensitive上限、旧最大phaseを個別に壊し全てexact1行動失敗で検出した。blackboxは別mainをspawnするため変異ごとにstandalone exampleをbuildし、古い成果物を使わない。最後に原文SHA256の一致を確認して復元し、最終両OSを再検証する
- 限界: 消去試験は所有したinitialized live領域の安全な検査で、旧allocationの解放後読取り/新unsafe observerを追加しない。caller/serde/依存/allocator/OS/register全copyの消去保証ではない。最初のroot helperはformat文字列のbrace1箇所でcompile拒否になり修正したが、製品不具合/行動反証へ数えない。usual testのNode/Java/ACS/live依存を増やさず、commit前の秘密検査も以後uvの明示env-file＋Python標準libraryで実施する
- 影響: taskcheck R1は0件。root/authorの追加探索はいずれも0。strict/明示stage/秘密検査/local commit/clean確認後にT2へ進み、本taskで後続scenarioの実機成功を主張しない

## D5: readonly probeの新native requestと原典数値を固定する
- 決定: version1/config（共有Configuration）/scenario=read_only/userとpasswordのUTF16整数配列/optional非nullfactor/required unsigned operation_timeout_ms（1..30000）を一つのrequestとして全admitする。unknown/duplicate/null/late invalidをruntime/Client::prepare前に拒否し、static PCML3programをcompileして最悪出力を予約する。self-checkはstdinを読まず3programを実compile/prepareし、固定5key JSONでnetwork=falseを報告する
- 原典/既存実測: rootはH2ProgramResearchLive/H2ServiceResearchLiveの原文を読み直し、L1/L6の2fresh実機経路へ接続した。QUSRJOBIのreceiver128、length128、JOBI0100幅8、現在job指定幅26、internal job幅16、error提供8、job比較範囲8..50は既存観測の事実である。getterはnoargs/明示37/整数+errno8で、0も正常。errno常時0を要求しない
- 再確認: internal jobの空文字をzero16と推測しない。actual bundled AS400Text.classをscratch抽出/CFRし、toBytesのpaddingを直読した。独自Javaから16byte空/26byte星を2freshで変換し、CCSID37の空16は全64、星prefix92と残り64を確認した。数値だけverification/source-current-job-text-t2.jsonへ記し、vendorコード/XML/コメントを持ち込まない。JREにjavapが無く、最初の明示javap呼出しは実行前に失敗したためCFRへ戻した。これをprotocol成功/失敗へ数えない
- 内部契約: native ClValue::qualifiedはCLの左から右であり、実cl::walk_valueがCDMLのqualifier順を反転してzipすることをrootが実読した。OBJはQSYS/QUSRJOBIの順に与え、CDML宣言順から推測して逆にしない
- 影響: authorはRust内部の新example/peerだけ、rootは原典/数値/独立blackbox/OS/工程を所有する。T2追加原典owner AS400Textへの探索1を数え、coding累計1とする。通常Cargo/製品へのJava/Node/live依存は追加しない

## D6: readonlyの成功と停止をcompiled mainで検証する
- 決定: 新probeは同じCommandClientに通常job3回/PCML job1回、通常command1回、service2/PCML service2、定義取得2要求とcached typed CL1要求を流す。11step/通常相関2..13の12要求、属性1/EndJob0を合成peerで検査し、job42byteとgetter整数は消去RAM内だけで比較する。getter0を正常に受け、errno9/i32最小値も独立metadataとして保持し、0や別経路での同値を要求しない
- 出力: top/step/closeは閉じた欄だけ。全入力/固定schema/資格情報/config/最悪出力をruntime前に検査し、raw/名前/本文/実識別子/digestを返さない。固定readonlyというscenario名は任意host業務のsandboxや定義取得の無副作用保証ではない。一般Rust低位APIの能力/上位認可は別責務
- 反証: 正常な長さ/RC/型のまま、2回目job/PCML getter/最後jobを異なる値にし、PCML service API拒否も別caseで停止を検査した。18種類のsource変更は全てmainを再buildしてからexact1行動失敗で検出し、2原文のSHA256を復元した。failureを正常closeで成功へ上書きしない。通常/compiled replay/Source/mutationの数を合算しない
- 初期補正: Cargo example重複宣言1、private row関数のshadowing E0618、testのchunks_exact lint、共有peer helperのunused lintを最小補正した。前2件のcompile拒否/lintを行動反証へ数えず、public API/Copy/Cloneを追加しない。PCML helperはgraphからviewを取り直す
- 留保: PCML jobだけのidentity不一致、より広い途中失敗/queue/close faultはT4/親統合の射程。native実ホストと全consumer統合はまだ未確認であり、子のpeer成功で空欄を埋めない。taskcheck各0、root追加探索1/author0、coding累計1。最終両OS/Node無し/self-check結果はverification/t2-verification.jsonへ記録し、strict/秘密検査/local commit/clean確認後にT3へ進む

## D7: 非blocking acceptとblockingな合成peer読取を分ける
- 背景: Linuxの全432とcompiled replayは成功したが、最初のWindows全行列はprogram_probeの2testでError10035/WouldBlockとなった。新peerのlistenerはbounded acceptのためnonblockingにする一方、accept後のstreamでblocking状態を明示せず、read_exactが即時拒否していた。失敗は最終Windows成功へ混ぜず、試験開始前環境エラーとも扱わない
- 決定: acceptの成功枝でstream.set_nonblocking(false)を明示してから既存5秒read/write期限を設定する。listenerの10秒accept期限は維持する。library/main/ABI/認証や会話期限は変更せず、合成fixtureの入出力設定を両OSで同期する
- 検証: actual Windows2testの行動失敗を記録し、修正後にLinux/Windowsの同fixtureを含む全行列とNode無しを同じ固定sourceで再実行する。先行Linuxと失敗Windowsは別証拠で、最終結果へ上書きして無かったことにしない。rootのR1/R2はこのfixture補正前の0件であり、補正はrootが5観点で確認し正式reviewの確認対象へ残す。上限を迂回した追加taskcheckはしない
- 影響: 予期しない追加implementation owner探索は無くT2 root1/author0、coding累計1を維持する。失敗logのOSユーザーパス等は追跡せず、固定分類/数値の要約だけをverificationへ残す

## D8: queue送信はACSのQMHSNDM経路を使い、診断IDと受信予算の根拠を訂正する
- 原典: rootはactual bundled MessageQueue.sendInformational/send、ErrorCodeParameter、RemoteCommandImplRemote.parseMessages/AS400ImplRemote.parseMessageを原文で読み、親H2QueueResearchLiveのL3/L4二fresh実機と照合した。型/バイト配置の事実だけをverification/source-queue-send-t3.jsonへ持ち帰る
- 送信: QMHSNDMの10引数はID空白7、message file空白20、job codecの本文bytes、本文byte長BEi32、固定37の*INFO幅10、宛先object10/library10、宛先数BEi32=1、reply queue空白20、returned key出力4、ErrorCodeParameterの入力0word/出力8。Source default error constructorはactual jarを独自2freshで呼びinput4/全0/output8を確認した。returned send keyの値をreceive keyへ推測して結び付けない
- 不在: CPF9801は既知の診断formatのfield1を、command属性の実job codecで明示比較する。SourceがIDへ使うconverterはmessage text CCSIDとは別である。nonzero wireRC/Ready/完全に既知の診断と一致した場合だけ不在を確認し、本文substring/unknown format/別コードで推測しない
- 訂正: 親research A2の「会話64frame/32MiB」は用語誤りなので取り消し線を残して訂正した。現在のframe.rs::Budget::receiveは受信数を数え、connection.rsの各Exchange生成でnewになる。probeの全32要求を一つの累積受信枠と誤解せず、既存native上限を緩めるコードを作らない。公開referenceは既にexchangeと正しく記載している
- 探索: ErrorCodeParameterの追加原典ownerとframe.rsの受信budget ownerへ戻った2回をT3 root追加探索に数える。authorの内部探索は別に受け、現root累計は3。Source値/正常高位send/RCVM0200の実機事実は親L4、nativeの実機成功は親統合まで未確認

## D9: queueの所有は作成成功とjob同一性に結び付けてから削除する
- 決定: scenario=queueを明示したrequestだけ、固定generic名VERIFYQをQTEMPに作る。現在job baseline→既知CPF9801による不在→CRTMSGQ成功→job一致を確認し、本文3/10/40のQMHSNDM→Same二回→Old→Any empty→First Same→実keyでRemove→Any emptyを行う。Remove keyはInvalidatedのまま、旧keyへ補完/比較しない。最後にwait1秒のemptyとelapsed範囲を検査する
- cleanup: 作成成功を確認し会話Readyであっても、削除直前にjobをbaselineと再比較する。一致できるときだけDLTMSGQ一回と既知不在確認を行う。post-create又はpre-cleanup job不一致、create結果不明、会話破損/取消では削除/別socket/retryを行わず、cleanup未確認/remote結果不明を残す。main失敗時もこの条件を満たす場合だけ明示finally cleanupする
- 区別: preexisting queue/未知不在は作らない・消さない。created確認後の正常cleanupとmain結果、cleanup失敗、normal local closeとremote job終了未確認は独立に出す。固定scenarioは権限制御の代替や一般の無副作用保証ではない
- 影響: 通常32要求（相関2..33）と属性1、EndJob0になる。各段階/3cycleの出力最大をruntime前に予約し、本文/key/job/digestを出さない。operation_timeoutがhost wait1秒より短くても独立したlocal期限のまま、remote完了を補完しない。親実機2fresh/Source/Linux/Windowsの結果は後続で確定する

## D10: queue本文は65535指定のDataだけを比較しText fallbackを入れない
- 背景: authorは既存子03 D28のrawdata経路を指摘し、rootはactual MessageQueue.receiveの原文を再確認した。SourceのRCVM0200はData returned@152、Text@160、Help@168で、高位getTextはTextが無ければDataを文字化する。高位の文字getterと低位raw本文を同一のbyte領域と推測しない
- 決定: queue scenarioは既存ReceiveOptionsへconversion_ccsid65535を明示し、Part::Dataのreturned bytesだけを送信payloadとRAM比較する。Part::Textへのfallback/暗黙decode/trimを作らない。子03 D28ではactual Sourceとdirect65535で末尾zero/全zeroを二fresh×3条件で確認済み。今回の3/10/40本文native検証は通常peerと後続の実機で確定し、この過去の観測だけで済んだとは扱わない
- 影響: QMHRCVMはoptional第10引数付きだが要求回数は変わらない。QMHSNDM送信はSource default ErrorIO0word/output8、受信は既存native APIのerror8規則を維持する。いずれも同じprogram/guardを使い、libraryや一般UIの表示policyを変更しない。既存Source/nativeアンカー内の確認なのでT3追加探索2/coding累計3を維持する

## D11: T3初期compileとpeerの仮定を補正し公開APIを広げない
- 背景: 初回compileはexampleからprivate Budget::bytesを2箇所呼んだためE0624で拒否された。既存公開ValueType::Text::encode_ownedで固定target20と実codecの診断IDを生成する形へ補正し、libraryのvisibilityを広げない。原典の要求事実は変えない
- 訂正: 最初のcompiled peer3試験は受信error初期値をprovided8と仮定して失敗した。rootはactual MessageQueue.receive/ErrorCodeParameterを再読し、既存message_queue::prepare_receiveと子03 D1/D28も確認した。送信も受信もInput4zero/Output8であり、provided8を創作してはならない。D10の「error8規則」は出力容量のことで、provided値8を意味しない。誤りはpeer期待だけをzeroへ直し、正しいlibrary/mainを変えない
- 検証: 全てのqueue CLを完全UTF16 requestで検査し、固定QTEMP target以外へ変えてもpeer成功してしまう穴も閉じる。sender/receiver programとQSYSの数値検査もある。初期compile拒否と初期peer3失敗は後の成功/行動変異数へ混ぜず残す
- 影響: author追加探索0。root追加2/coding累計3は維持する（既存アンカーの原物再確認）。native liveはまだ未確認。通常試験/反証/両OS/独立点検を同じ最終sourceで行う

## D12: T3の正常32要求と所有停止をcompiled mainで反証する
- 決定: 実queue本文はDataだけ、receive CCSID65535、sendとreceiveのkeyを推測して結び付けず、RemoveはInvalidatedを確認する。正常32要求/3cycle、同じsocketの3回job観測と削除直前の一致をpeerで検査する。受信helperはprivate KeyExpectationでusable参照/無効を区別し、8引数lintを抑制せず解消した
- 検証: author peer3関数/予約1、root独立診断2関数（既知3format＋拒否6条件）の新規計6関数。未知診断/未知尾部は既存CommandClient規則でClosedとなりEndJob無し、それ以外の完結した拒否は正常local close可能という差も検査する。送信API拒否後の安全finally、post/pre job不一致、作成未確認とwait timeoutは別case
- 反証: 22種類を各main再build後にexact1行動失敗で検出し、原文SHA256一致で復元した。削除target、sender program、error初期値、recipient数、payload、受信CCSID/Data/選択/action/key、診断ID/codec/RC、job同一性/未確認、main失敗とcleanup成功の区別、予約32stepを個別に壊す。compile拒否/lint/初期peer失敗は検出数へ混ぜない
- 影響: 独立taskcheck R1指摘0。通常行列/Node無しと意味変異の件数を合算しない。最終両OS検証とverification/t3-verification.json、strict/秘密検査/local commit/clean確認後にT4へ進み、広い内容不一致/cleanup失敗/分割等は後続へ明示する。追加探索はroot2/author0/coding累計3

## D13: T4は同じchild ownerから両native入口の全admissionを検査する
- 背景: T1/T2には個別入口のschema境界があり、T3追加queueを含む新consumerの対同期をT4で確認する。rootは既存test用process ownerへ固定Probe enumだけを足し、client/readonly/queueの3経路を同じbounded stdin/stdout/cwd/no-tools ownerで起動する。製品request/config/compatibility parserは増やさない
- 決定: late credentialとoptional factorの容器/要素、config/ports等の容器、escaped duplicate/signed zero/trailing documentを、実在するown loopback listenerが一度もacceptしないことと固定拒否JSONで検査する。programの入力上限ちょうどはsilent peerのnetwork timeoutまで進み、+1 whitespaceだけは通信前に拒否する。単なる失敗終了だけで事前検査と見なさない
- 原物: Password::newは最大128 UTF16だけを検査し、空やNULをschema不正と決め付けない。AdditionalFactor::newもempty/4096byte上限でありNUL禁止とは書いていない。rootは実auth/credentials ownerへ1回追加探索し、この事実を見て共有invalid matrixからNULを除外した。invalid surrogateと型/整数範囲は各自の境界として残す
- 影響: rootはadmission_oracles/process/親mod、authorはfault_tests/fault_peer（必要時queue fixture）のみを編集し、Cargo/fmtはsource freeze後に直列で行う。raw/typed/cleanup異常とsecond accept不在の有限観測はauthor側、原典/OS/変異/記録/commitはroot。T4 root追加探索は現1、coding累計は現4

## D14: T4はraw/typed/所有/閉鎖を別の反証条件として残す
- 決定: author8関数/readonly7＋queue17の24scripted cases、root4関数の3入口admissionを追加する。PCML jobだけのidentity差、正常fragmentation、raw途中断/typed解釈拒否/stale/queued-extra、Data/Text/partial/key/empty、作成確認後の期限/fatal、main成功後のjob拒否/delete拒否・不足/削除後不在未確認を、故障前prefixと最初の失敗stepが一致することから検査する。top/nested/stepのexact keyと数値/固定分類以外を出さない点も確認するが、全型/enum schema validatorはT5へ残す
- 計器: nonblocking listenerからacceptしたstreamはD7の既知Windows事実に従いblockingを明示する。stale未読dataを持つ閉鎖ではEOFの他RST/abort/broken-pipeを許す一方、timeout/通常dataを閉鎖へ見なさない。signon/serviceのsecond acceptは各150msの有限窓で観測し、無期限の不在証明とは書かない。queued-extraは次の明示要求が送られた後に発見し得るので、未送信や副作用無しへ丸めない
- 期限/反証: 250msのReadDeadlineはprocess起動とbootstrap込み2秒未満、joinの観測窓は別に検査する。19種類をmain二つの事前build後exact1行動失敗で検出し5原文hashを復元した。期限を3秒へ延ばす変異は実際に2秒上限で落ち、staleのtransport相関照合を外す変異は後段も拒否するがinvalid_frameへ分類が変わることを検出した（staleが成功したとは書かない）。その他はPCML identity、内容/key/partial/empty、typed拒否記録、finally/cleanup/削除/不在、早すぎるwait、fragmented read、lossy UTF16、duplicate、stdin lookahead、未知metadata fieldを壊す
- 影響: 独立taskcheck R1指摘0。初期unused-unit/u32-multipleのclippy2件はtest表現のみ補正し、compile/行動反証へ数えない。製品/library/support/既存queue fixtureの最終差分は無い。auth/credentials ownerとtransport frame ownerへのroot追加探索2、author0、coding累計5。最終両OS検証とverification/t4-verification.json、strict/秘密検査/local commit/clean後T5へ進む。native host/GUI/実OSのpartial-write/synchronous即時中断はこのtaskでは未確認

## D15: T5はnative OSの子所有とclosed receipt検査に限定する
- 決定: Python標準libraryだけの明示env providerとcompiled binary pathを使い、旧config/自動.env探索/秘密argv/自動build/汎用command入口を作らない。host UTF8 bytes、user/password/factor UTF16 unitsの新native requestを有界stdinへ渡し、runtimeや文字正規化は既存probeに委ねる。資格情報/接続先/下位例外/子のraw stdout/stderrは記録しない。CPython/OSの全copy消去は保証しない
- 子所有: harnessとbinaryは同じnative OSで実行する。Linux/POSIXは新session/process group、Windowsはstdin書込開始前に新しいprivate Job Objectへ割り当て、KILL_ON_JOB_CLOSEを指定する。WSL親からWindows exeを直接launchしてkill成功を推測しない。native Windows Python3.14.0とLinux Python3.12.3の導入を確認したので追加導入や利用者判断は不要。macOS実機は無い
- 根拠: Microsoft一次資料Job Objects/AssignProcessToJobObject/SetInformationJobObject/JOBOBJECT_BASIC_LIMIT_INFORMATION/JOBOBJECT_EXTENDED_LIMIT_INFORMATION/OpenProcessをrootが直読した。情報class9、kill-on-close0x2000、process権限SET_QUOTA|TERMINATEとpointer幅のstruct事実だけを独自実装へ使う。https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects 、https://learn.microsoft.com/en-us/windows/win32/api/jobapi2/nf-jobapi2-assignprocesstojobobject 、https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_extended_limit_information
- 原物優先: 内部inventoryのphase列挙はsupport/mod.rs::phase_nameと異なっていた。rootが原物を開き、prepare/dns/mapper/tcp/tls/attributes/seed/authenticate/exchange/command_attributes/command/program/definition/queue/pcml/closeを正とした。inventoryは正式点検ではなく件数に加えず、ProgramError codeも実error.rsのclosed列挙を使う。source/API要約を正典にしない
- 検証: usual testは合成childだけで、deadline/stdin EOF/出力量/重複・余分・不完全JSON/閉schema/exitとの整合/漏えい/子孫終了を両native OSで確認する。2freshの本物Source/Linux/Windows実行は親統合testへ渡し、子で実機成功を埋めない。T5追加探索は現root2（program error code owner、Windows Job一次API owner）/author0、coding累計7

## D16: T5の20合成試験とnative OSごとの子所有を閉じる
- 決定: 全object key/型/整数範囲/enum/処理順・cycle・成功とexit・ownership/cleanupの実producer関係を検査する。非zero不在RC、errno非zero/i32最小値、main失敗＋safe cleanup成功、作成未確認と削除済み不在未確認を別に許す。unknown/duplicate/float/nonfinite/trailing/不足JSON、API拒否をsuccessに変えた値、Remove keyの補完を受理しない
- 秘密/反復: 通信先と資格情報は選択envだけ、child argvはbinary path一つ、child envはOS用2項とabsent PATHだけ。64KiB stdout/4KiB stderrを並行drainし、stdin EOF/期限/終了/pipe回収とowned cwdを検査する。validschemaの固定tokenや数値とsecretが偶然一致しても自由本文の漏えいと扱わず、invalid stdoutやstderrのUTF8/UTF16/JSON文字・数値配列候補は漏えい分類してrawを捨てる。短いsecretのscanや全copy消去を完全保証しない。2..8明示fresh反復は成功時だけ続け、失敗では次run/cleanup接続を始めない
- 計器: 最初の中断試験はtime.sleep全体を繰返しKeyboardInterruptへ置き換え、subprocess.waitまで何度も中断してexit130となった。単発signalを模すoneshotへ補正し、残存する当方fixture/sleep process無しを確認した。製品不具合/行動変異数へ加えない。Python bytecodeは変更fileをnative interpreterのCHECKED_HASHで生成し、mtime/同sizeのcacheで変異を見逃さない。Windows最終準備driverの複雑な-c引用は試験前SyntaxErrorになり、owned helper fileへ移した。これも試験失敗件数へ混ぜない
- 点検/原文: R1途中でreviewerは読取内容の差を報告したが、実mtimeはcontract15:19:14UTC/unit15:20:50UTCでstart15:21:12UTCより前、現在原文hashも採った。途中source変更と断定せず原因未確認を残し、最終currentについてR1指摘0を受領した。R1後はDELIVERIESの同値共有とbool/CLI/符号化候補/owner語彙同期testを足しR2指摘0。第三回taskcheckは行わない
- 検証: 新規20 unittestは合成metadata/childだけ、native Linux Python3.12.3とWindows Python3.14.0でNode無し成功。24種類（Linux22/Windows2）は各exact1行動失敗で検出し3原文hashを復元した。Windows Jobのkill flag/assignment、POSIX group停止を外すとown descendantが動き続けて落ち、試験finallyでその自作PIDだけを停止する。子孫のOS親によるreapやPOSIX親SIGKILL/OS停止は保証しない。直接childはreapし、正常終了時のpipe保持子孫も停止する
- 結合/限界: 本物の両OS compiled probeをsilent own loopbackへ当て、readonly/queueのopening timeout metadataをharnessが正しく検査し、失敗で反復が1に止まることを別に確認した。これは安全な合成失敗であり実機成功/2fresh host反復ではない。CAはhelperとして16枚/各64KiB/合計128KiBへ縮小し、実証明書構文とTLS認証はnative producerへ任せる。同期OS API/CPUの即時中断、悪意ある差替binaryのsandbox、remote job終了ackは保証しない
- 影響: Rust/library/examplesはT4から不変なので450件を新規再実行したようには数えず、T4証拠をsource不変で引き継ぐ。実機Source/Linux/Windows二freshとGUI/全workspaceは親統合へ残す。T5 root追加探索2/author0、coding累計7。最終20＋loopback/秘密検査/strict/local commit/clean後にT6へ進む

## D17: T6は公開手順とsmoke前提、親統合の現在表を同期する
- 決定: 新native-hostserver-program referenceへ実Rust入口/closed probe/副作用とcleanup/限界/同OS Python harness/後続QGY・SQL・workflow・spoolを集約する。README/AGENTSとclient/PCML/値referenceを直参照へ同期し、一般業務UIの未実装と低位API/probeの実装済みを区別する。新Rust sampleを増やさず実compiled pcml_nativeへリンクする
- 対同期: `.aidev/config.yml`へNode無しprogram self-checkとstdlib harness試験を追加し、AGENTSのsmoke前提をclient examples事前buildへ更新する。pure defaultのI/O依存を変えず、検証のためのclient featureを明示する。実機を通常smokeへ入れない
- 引渡し: 親integration-checklistで子01〜04の実装と子05合成/driverをDone、Source/Linux/Windows各2fresh、全workspace、Windows launcher/GUIを今回親のPendingに分ける。過去の子test-resultは歴史snapshotとして残し、後で解消した子04/probe等の留保を現在pendingへ再転記しない。保証対象外と未確認の区別も残す
- 根拠/影響: rootは実CommandClient/definition/queue/PCMLの公開symbolsとproducer/helperを確認し、read-only内部inventoryを各子test-result/reviewの索引に使った。一次照合や実機成功は推測しない。追加探索0、coding累計7。文書/起動設定のtaskcheck・適切な両OSCLI/Node無し/専用X11 smoke・strict/秘密検査/local commit/clean後、crossと正式test/reviewへ進む

## D18: T6の公開手順と5 smoke commandを実行確認する
- 検証: 最終相対link43件はfile/anchorとも0broken。workspace/SCS例/client例を直列事前buildし、専用XvfbのX11/software renderingでHTTP/Tauri/SCS、pcml_native、program self-check、stdlib20試験の計5 smoke commandが成功した。aidevの起動eventは親metricsへ記録され、子の正式test承認とは分ける
- 両OS: native Windows MSVC client examplesをbuildし、Node無しPATHで実pcml_nativeの2argument/71byte、program self-checkの3PCML/networkfalse、文書通りpy -3 -Iの20合成試験を確認した。このtaskでWindows GUIや実ホストを実施したとは扱わない。Rust/Python実装はT4/T5から不変、450/20を新規別集合へ加算しない
- 点検: T6 R1の最終返却は指摘0。結果再送の配送確認で重複reportも試みたがCLIが既存start1/report1を検出して拒否し、taskcheck statusは1round/0findings/unreported無しのまま。新しい点検や件数として追加しない
- 計器: receipt初稿は$を独立した行頭と仮定してassertで停止した。実logを開くとprogram self-checkが改行を出さず次の$が同じ行に続いていた。configの5個のexact command各々とpass/実exit0を照合し、誤った4を記録しない。製品/試験失敗として数えない
- 影響: 起動・参照・引渡しだけの変更へ不要な新unit/意味変異は足さず、実コマンドとlinkの検査を採用する。strict/秘密検査/local commit/clean後、全6taskのcross・正式test/reviewへ進む。coding追加探索累計7を維持し、親の実機/全workspace/Windows GUIのPendingを勝手に埋めない

## D19: 親実機で見つかった成功targetの誤選択を、既知拒否のcontrolへ訂正する
- 背景: 親統合Linux native readonlyは前9step成功後、defined_commandがnot_sent/Readyでtyped構築拒否となり停止、close成功。原文receiptは親test-resultへ保存した。rootが実ACS getXMLを2fresh開き直すとCHKOBJはDep/DepParmを含み、子03 D3/D18の意図的Unsupportedと一致した。libraryの拒否を緩める欠陥ではなく、当子T2が既知未対応targetを成功fixtureに選んだ欠陥である
- 決定: 通常のQSYS/CHKOBJ存在検査は保持する。定義の取得とcached typed構築/送信は無引数QSYS/RTVJOBAを使い、実command converterの既知diagnostic CPD0031、非zero wire RC、Supportedな返信/診断、Readyを全て確認した場合だけexpected_host_refusalを成功controlとする。最終job一致・closeも必須。型付きCLによる業務成功は未確認と明記する。任意host拒否を成功扱いしない
- 理由・代替案: RTVJOBAはactual ACS getXMLとdirect CMDD0100がRAM一致し、native pure parse/buildが独立literalへ一致した（2fresh）。Source CommandCallとQCMDEXCの両経路×2freshは各CPD0031を返し、処理後も同jobだった。一般的な非CL環境からの禁止は[IBM RTVJOBA](https://www.ibm.com/docs/en/i/7.4.0?topic=ssw_ibm_i_74%2Fcl%2Frtvjoba.html)にも明記される。これを別の正経路成功へ水増ししない。DSPLIBLの非対話spool、DLYJOBの未知Dep/範囲、CHGLIBLの未知prompt/関係metadataや状態変更を避ける。Dep一般対応をこのprobe修正へ紛れ込ませず、新しい低位API/互換を作らない。親AC2はhost拒否/結果/closeの検証を含み、各consumer業務成功を必須とはしていないと独立内部reviewでも照合した
- 影響: receiptの成功control語彙を明示追加し、Python/peer/最大出力/公開手順を対同期する。loopbackでRC0/誤ID/unknown format/不足診断/Closed等を拒否し、目的の差を変異で確認する。親T5は子review完了まで未完了へ戻す。Sourcehelper初稿はsource-launcherの別classloaderによるIllegalAccessError、次compileは変数重複で失敗した。compiler exit確認後のclass起動で採った2freshだけを正式事実とし、古いclass実行を別観測へ数えない。raw XMLやhost識別子/値はRAM以外へ保存しない

## D20: 拒否controlの結果契約と既存ownerの含意
- 背景: T7の新成功語彙は一般的なRC0成功と違うため、producer/consumerの対同期と独立した負例が必要になった
- 決定: Pythonはexpected_host_refusalをreadonlyのdefined_commandかつok/cached/非zeroRC/Ready/ReplyReceivedだけで受理し、別step・queue・失敗prefixへの流用を拒否する。失敗prefixを使う負例は、通常成功行のRC規則やqueueのcached=falseに隠れないようにした。既存同値定数の二重定義も当owner編集時に一つへ整理する（正式R1 nit解消）
- 理由・代替案: internal authorが実OperationReply::deliveryのconst ReplyReceivedと、OperationGuard::executeが完全decode/絶対期限検査後だけreplyを構築することを確認した。cached retrievalのNotSentとexecutionのReplyReceivedを混同しない。rootはwire::decode_callが未知CP/未知message解釈をraw Unsupportedへ集約するownerを開き直した。raw Supportedがmessage Supportedを含意するため、後者だけ除去する変異まで独立検出できると主張しない
- 影響: taskcheck/意味変異/両OS回帰前にsourceをfreezeする。rootの追加探索はwire集約owner1、authorのdelivery owner探索は別途集計し、前6task累計7と合算する。親の失敗を削除せず、修正と正式子再test/review後に新しい親test roundを開始する

## D21: T7の両OS通常・反証・修正後実機を確認する
- 背景: source freeze後、rootがfmt・直列Cargoと両native OSを検証した。一般library/support/mainは変更していない
- 決定: Linux/Windowsのpure305/client452、同452のNode無し再実行、examples/clippyとLinuxfmt/checkが成功。Pythonは両native OSで21 passed。修正後のreadonly実機はLinux/Windows各2freshで11step、定義cached/非zeroRC1024/known refusal/Ready/ReplyReceived、最終job/getter比較、closeを確認した。root測定のSource2経路×2freshと整合するが、typed CL業務成功へ読み替えない
- 理由・代替案: 6Rust＋4Pythonの10変異は各exact1試験関数の実行失敗で検出し、compiler拒否ではない。Closed/unknown判定を崩した変異でも後段library guardは実要求を止めるため、記録はcontrolの誤分類検出であり業務成功や安全境界突破ではない。変異2fileはhash復元一致、standalone main再build後integration21/example6/Python21/fmt成功。新しい試験集合として452/305/反復を加算しない
- 影響: T7独立点検R1・全7task cross R2は各0件。root追加探索1/author0、coding累計8。計器のtmp receipt名をRust/Pythonで共用してWindowsの一方を上書きしたため、保存済みRust driver生JSONから同値のreceiptを別名復元し、現存Python receiptも別名保存、Linux Pythonは別名出力で再確認した。製品/テスト失敗ではなく、失われた実行を捏造・別実行へ加算しない。strict/秘密検査/local commit/clean後、子正式R2を通して親統合testを再開する
