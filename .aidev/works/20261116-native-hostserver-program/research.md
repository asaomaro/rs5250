# 調査: native command / program / service-program / PCML

原典の読取、合成入力の数値観測、安全実機の別経路反復を完了した調査記録。native実装の合格を意味しない。残る未確認と設計で定めるpolicyは末尾へ分離する。

## 調査の問い

- Q1: command属性交換・command/program要求・返答・メッセージの正確な境界は何か
- Q2: service-program ABI・圧縮・引数数/usage/長さ・ホスト能力の条件は何か
- Q3: command定義取得/CL構築/再利用と非program message queue受信の契約・副作用は何か
- Q4: PCMLの書式/型/参照/配列/値表現と、安全なnative処理の境界は何か
- Q5: 既存native ownerの再利用点、Linux/Windowsの検証経路、安全な実機呼出しは何か

## 原典と証拠の区別

実ACS同梱jt400.jar 21.0.6をrootが読む。scratchは`/tmp/ts5250-native-hostserver-reference`。`decompiled/`、`client-decompiled/`、`program-decompiled/`の対応クラスを参照する。同版公開sourceは探索索引、旧TSは機能索引であり、どちらも実ACSより上位に置かない。vendor表現・実wire・実識別子は持ち帰らない。

## 判明した事実

- F1: COMMANDはE008。`RemoteCommandImplRemote.openOffThread`は認証後にcommand属性交換を行い、server CCSIDとDS levelを保存する。DS>=10ではUnicode converter1200を使用する。`AS400NoThreadServer.sendExchangeAttrRequest/sendAndReceive/send`では属性交換にも通常の相関counterを割り当てる。認証bootstrapの相関0と混同できない。
- F2: `RCExchangeAttributesRequestDataStream`は34byte、request1001/template14。clientCCSID u32@20、NLV EBCDIC4byte@24、client version u32=1@28、末尾2byteは初期0。`RCExchangeAttributesReplyDataStream`は8001、RC u16@20、serverCCSID u32@22、DS level u16@34。末尾2byteの意味は未確認。実機のreply全体のlayoutはL8で確認した。
- F3: `RCRunCommandRequestDataStream`は1002/template1、message option@20。DS<10はCP1101にcommand bytes、DS>=10はCP1104にCCSID u32とcommand bytes。reply8002のRCはu16@20。`RemoteCommandImplRemote.runCommand`はRC0で成功とし、メッセージの有無を成功条件にしない。
- F4: `RCCallProgramRequestDataStream`は1003/template23、固定43byte、program10@20/library10@30/option@40/count u16@41。各引数はLL u32/CP1103/maxLength u32/usage u16/dataの12byte overhead。maxLengthは入力長と出力長の最大。出力usage2はwire22。null255はDS>=6で255、それ以前は1。圧縮しないinput/inoutは末尾zeroを省き、DS>=5のinoutは33、それ以外はusage+10。
- F5: 同クラスはmaxLength>1024の非出力引数をmaxLengthまでzero paddingしてから圧縮を試す。`DataStreamCompression`はzlibではなく2byte patternのRLE。escape27を二重化し、escapeを含まない同一pairが5回以上続く場合にescape/pair/countBE16（最大65535）を使う。短くならなければ圧縮しない。原典のdecodeは宣言長を越す再確保も行うため、nativeの予算/不一致の扱いは別途設計する。
- F6: message optionはDS<7で2→0、DS10で0→3/2→4、DS>=11で0→5/2→6、1は維持する（F3/F4各request constructor）。`RCCallProgramReplyDataStream`8003とfailure subclass9003はRC u16@20、出力record開始24。要求出力長>0の引数だけrecordを消費し、wireusage22/23はRLE、他は宣言長のzero領域へ実bodyを配置する。宣言長と実長の検証方針は未確定。
- F7: `RemoteCommandImplRemote.parseMessages`のcountはu16@22、recordsは24から。CP low byte6は7個の可変長field、7はjob/program/時刻/CCSID等も含む拡張field群、それ以外は旧固定配置を読む。H0のCP112A/112B count envelopeと同一ではない。全文と未知fieldの保存境界は未確定。
- F8: `ProgramCall.setParameterList`はhost VRM>=0x70100で255、以前またはVRM不明では35引数まで。`ServiceProgramCall.run`はVRM>0x70200で248まで、それ以前は7まで。8以上は全引数referenceを要求する。比較の等号の違いを消さない。
- F9: `RemoteCommandImplRemote.runServiceProgram`はQSYS/QZRUCLSPの通常program callへ7個のprefix引数を付ける。qualified name20、NUL終端procedure、return format u32、parameter format u32配列、count u32、error buffer、return bufferの順。alignment要求時はこのprefixの合計を16の倍数にするためerror bufferを拡張する。public整数return1は`ServiceProgramCall.run`でwire3へ変換され、return buffer8byteの先頭int32が値、次がerrno。voidは4byte。副作用を持つprocedureの自動再送はできない。
- F10: IBM公式[QZRUCLSP API](https://www.ibm.com/docs/en/i/7.5.0?topic=q-call-service-program-procedure-qzruclsp)はformat1をBINARY(4) by value、2をpointerと定義する。7以下は混在、8..248は全pointer。ACS public setterの緩い長さ受理をby-value任意長ABIの根拠にしない。

## 実装アンカー（変更前）

- A1: `crates/hostserver/src/wire.rs` `Header::decode_prefix`/`FrameView`/`encode_frame` — checked frameとSecretBytes owner。generic bodyのTLV解析は明示操作。
- A2: `crates/hostserver/src/client/connection.rs` `FramedConnection`/`Exchange` — stream単独owner、future取消でclose、~~64frame/32MiB会話予算~~（子05 D8訂正: 正しくは各exchangeの受信64frame/計32MiB。`connection.rs::Exchange`が`frame::Budget::new()`を持つ）。moduleはprivateで、business moduleへの接続点はまだ無い。
- A3: `crates/hostserver/src/client/connection.rs` `Connection`と`bootstrap.rs` `checked_decode` — 公開metadata/service/peer_ip/closeのみ。認証に使用したhost VRMはConnectionに保持していない。PCMLのVRM条件に推測値を与えない。
- A4: `crates/hostserver/src/handshake/diagnostic.rs` — privateな認証専用envelope。F7のcommand envelopeへ無条件共用しない。
- A5: `crates/ebcdic/src/codec.rs`/`text.rs` — encodeはsubstitution count、EBCDIC decodeは置換/一部正規化を行う。strict/固定長/secret所有のprogram値契約はまだ無い。
- A6: `crates/base/src/identifier.rs` — trim/uppercaseする汎用識別子。errorに入力値を含むのでhost固定errorへの無条件流用は不可。
- A7: command definition/message receive/PCMLのnative module — 未実装。原典の対象method/formatを調査後に追加先を設計する。

## 残った未確認事項 / designへの申し送り

Q1/Q2はF1..F10/N1..N6/L8、Q3はF11/F15/F16/F21/L1..L7、Q4はF12..F14/F19/F20/N4/N7、Q5はA1..A10/P1/L1..L9に根拠を揃えた。未測定のhost能力境界、将来のXML型、上位認可/UI、Windows native業務実行は未確認のまま次工程へ引き継ぐ。native公開面・strict文字変換・予算・エラー・依存の採否は事実を入力としてdesignで定める。

## 影響範囲 / 実装時の注意

pure wire/値/PCMLと任意clientの境界、Connectionの能力metadataと所有exchange、ebcdicのlossless変換、後続QGY/SQL/spoolが影響範囲。旧TSの機能索引にある定義取得/CL構築/cacheとmessage受信も独立機能として扱う。新規native APIを設計し、旧Node型/JS値/API aliasは作らない。実機でmessage既読化/除去を単なるreadと数えない。


## 数値観測（原典実行、実機とは別）

- N1: own scratch `ProgramWireFacts`から実ACS jarのconstructor/codecを2個のfresh JVMで呼んだ。入力は専用の合成配列のみ。`research/program-wire-facts.json`の168 program条件（8 DS×3 option×7 usage/length条件）、15 command条件、6 RLE条件は全て一致した。2回分を独立case数へ加算しない。
- N2: 1024byte zero入力は末尾zero省略でbody0/usage11、1025byteはRLE body6/usage21。入力と出力1025の混在はescape二重化を含むbody12/usage23。DS4→5で非圧縮inout13→33、DS5→6でnull1→255。RLEは4pairでは非採用、5pairで5byte、65535pairはcountFFFF、65536pairはFFFFの後にliteral pair。いずれもSource自身のdecodeと元配列が一致した。これはnativeの一致・host受理の合格ではない。

## command definition / PCML原典の追加読取

- F11: `Command.refreshXML`はQSYS/QCDRCMDDに6引数（qualified command20、receiver長u32、DEST0100、receiver、CMDD0100/0200、error code）を渡す。最初receiver8でavailableを読み、available+8に拡張して再呼出し、offset8からreturned byteをUTF8として読む。CMDD0100は構築に必要な情報、0200は追加情報を含む。返却長の実測はL7にある。
- F12: 実ACS `com/ibm/as400/data/pcml.dtd`はroot version1/2/3/4/6/7/8、root直下struct/program、programのdata/struct、dataの11型（char/int/packed/zoned/float/byte/struct/date/time/timestamp/varchar）を列挙する。旧TSの7型をPCML全体の定義として扱わない。実装する範囲と明示拒否はdesignで定める。
- F13: `PcmlSAXParser`constructorはPCMLにbundled headerを前置しSAX validationを行い、`startElement`はpcml/program/struct/dataを各nodeへ変換する。XPCMLは別変換経路である。ACSがJava資源を探索することをnativeの外部XML/entity/file探索要件へ広げない。
- F14: `PcmlData.checkAttributes`ではint長2/4/8（precision15/16、31/32、63/64）、float4/8、packed/zoned桁1..31かつscale0..桁数。char/byte/varcharは長さ参照を許し、count/CCSID/offset/outputsize参照はint nodeを要求する。passbyはPCML>=2かつprogram直接子、bidi>=3、trim/chartype>=4、dateformat>=6。参照解決・layoutの追補はF19/F20/N7にある。


- F15: 旧機能索引`command/message-receive.ts::buildReceiveParams`の実対象はQMHRCVMであり、QMHRCVPMではなかった。実ACS `MessageQueue.receive`もQSYS/QMHRCVMを9引数で呼び、receiver5120/RCVM0200を使用する。key無しは空白4byte、ANY等の型、SAME/OLD/REMOVE actionを明示する。公式[QMHRCVM](https://www.ibm.com/docs/ja/i/7.4.0?topic=ssw_ibm_i_74%2Fapis%2FQmhrcvm.html)は非program message queue、QMHRCVPMはprogram/external queueと区別する。requirementsの誤分類をD4で訂正した。
- F16: `MessageQueue.receive`はreturned8/available0をemptyとし、他は固定部176byteとdata/text/helpの各returned長（152/160/168）を読む。残存fieldやavailable長もあるため、nativeは失わず保存する境界を設計する。SAMEは新旧状態を維持、OLDは既読、REMOVEは除去。待ち0/-1/正秒の区別とkey要否はAPIごとに確認する。
- F17: IBM公式[QTEMP説明](https://www.ibm.com/support/pages/qtemp-library-description-and-other-faqs)はjobごとの隔離とjob終了時のobjects削除を明記する。共有libraryを推測せず接続jobのQTEMPだけを使う検証候補がある。同じjobとown queue cleanupはL3/L4で後に測定した。
- N3: own scratch `ServiceAbiFacts`は低位wrapperのopen/runProgramだけをown stubへ置き換え、実ACS `runServiceProgram`が生成する7prefixとsynthetic user paramsを36条件×2fresh JVMで採取した。全結果一致、target QSYS/QZRUCLSP、align有効かつ引数非空の全prefix合計が16の倍数。`research/service-abi-facts.json`。public VRM admission/実機実行の検証ではない。
- N4: own scratch `PcmlGrammarFacts`で実ACS source-PCML constructorへ61個のsynthetic XMLを与え、strict parse propertyを有効にして2fresh JVMで実行した。受理41/拒否20で一致。`research/pcml-grammar-facts.json`。null AS400でcallProgram無し、layout/値/hostの合格ではない。int/float長、decimal桁/scale、参照先int要否、未知attribute、passbyの親制約のparse admissionを観測した。


## 安全な実機調査（Source、native未実装）

- L1: `research/program-live-source.json`。実ACS jarのown helperで2fresh接続を用い、QUSRJOBI/JOBI0100の現在job（qualified jobは*、残り空白）を通常ProgramCallとPCMLの別経路で取得した。各回returned/available86、受信領域128。job識別子はRAM内だけで照合し、command実行を挟んでも同一job、PCML出力とも一致。QSYS/CHKOBJによる標準programの存在確認、Command.getXMLによる標準CHKOBJ定義取得、local disconnectも成功。実payload/名前/時刻は記録していない。これはSourceの可用性であってnativeの合格ではない。
- L2: `research/queue-initial-failure.json`は最初のqueue試験でSource高位receiveのFIRST呼出しが失敗した記録。own QTEMP queueの削除・不在確認は成功した。実ACS MessageQueue.receiveの選択分岐を再読するとFIRSTはreceiveの許可分岐に無い。定数の存在だけでそのmethodが受けると推測していた試験を訂正し、Source REMOVEは観測済みkey+ANY、FIRSTは通常ProgramCallの実API経路で測る。失敗を合格へ書き換えない。
- L3: own QTEMP queueは事前CHKOBJのCPF9801で不在を確認してからCRTMSGQし、作成成功した場合だけDLTMSGQを行う。current job識別子は作成前後RAM内で一致確認。共有queue/他job資産に触れず、Source高位send/receiveと通常QMHRCVM program callを比較する。最終結果はL4と`research/queue-live-source.json`を参照。

## 内部変換ownerの追補

- A8: `crates/ebcdic/src/codec.rs::Encoded/Codec::decode/Codec::encode`は通常Vec、置換数付きencodeとreplacement decode。`text.rs::decode_ccsid_text`はUTFのBOM除去とEBCDIC NEL正規化を行う。program値へそのまま流すとbyte意味を変える。既存`crates/ebcdic/tests/contracts.rs`の全SBCS/DBCS表・不完全pair・surrogate・BOM/endianness/NEL/932/943回帰を新規strict入口の数値資産にできる。既存APIを旧互換目的で包まず、owner/budget/固定長/切捨て禁止/Debug非露出の新契約が必要。
- A9: lock済みquick-xmlは0.42.0（Cargo.lock）。ローカルregistry Cargo.tomlはMSRV1.86、通常構成はmemchrのみ、async/encodingは別feature。公式Event APIはDocTypeとGeneralRefを別eventとして返す（[Event](https://docs.rs/quick-xml/0.42.0/quick_xml/events/enum.Event.html)）。採用時はUTF8限定のslice Reader、全体bytes/深さ/node/attribute予算、DOCTYPE/外部資源/未知entity方針をcaller側で明示する。既存lockはpure依存に既に結線されていることの証拠ではない。
- 注意: CFRのPcmlDataValues.toBytes表示はnon-char後もAS400Text castへ進むように見えたが、実jarのjavap bytecodeでは非char分岐が199へjumpし、char側153を通らない。逆コンパイルの見かけをACSの動作バグと断定しない。実機PCMLのint/byte成功とも整合する。

- L4: 訂正後の`research/queue-live-source.json`は2fresh接続で全成功。各回、own payload3/10/40byteに対してreturned/available179/186/216、Source高位SAMEとdirect APIのkeyがRAM内で一致、OLD後ANYはempty、direct FIRSTはoldを参照、Source key+ANY REMOVE後はempty。empty wait1秒は両回900ms以上6000ms以下。作成成功したown queueだけ削除し、不在を再確認した。
- L5: Source REMOVEで返る本文はown payloadと一致するが、返却keyは受信前keyと異なりzeroでもない（3長×2fresh接続）。先行2回の試験は同一keyを要求して失敗した（`queue-key-remove-failure.json`/`queue-remove-key-observation.json`）。REMOVE後はkeyが無効という公式契約に従い、nativeで一致を成功条件にしたり、返却keyを既存keyへ補完したりしない。返却keyの意味は未確認であり、一般的な再採番規則とも断定しない。

- F18: [IBM Qp2paseCCSID](https://www.ibm.com/docs/en/i/7.6.0?topic=q-retrieve-pase-i-ccsid-qp2paseccsid)と[Qp2jobCCSID](https://www.ibm.com/docs/en/i/7.6.0?topic=q-retrieve-job-ccsid-pase-i-qp2jobccsid)はQP2USERの無引数int getter。PASE情報未設定では0も正常であり、PASEを起動する必要はない。書込/資産作成を伴わないservice-program実機候補として確認した。
- L6: `research/service-live-source.json`。上記2getterをSource ServiceProgramCall、通常ProgramCallで明示したQZRUCLSPの7prefix、PCML service-programの3経路で2fresh接続反復した。全成功、return領域8byte、int結果は各回3経路RAM内一致・CCSID範囲、観測errnoはいずれも0。errno常時0や異なるjob間のCCSID値一致は契約にしない。実値/識別子/時刻は保存しない。native未実装。
- N5: `research/program-reply-facts.json`は実ACS getParameterListへsynthetic record24条件を2fresh JVMで注入し一致。非圧縮usage12/13は宣言長までzero paddingし、bodyが宣言を越えると拒否する。一方RLE usage22/23は宣言0/1/2/8/10/20の全てで実展開10byteを返す。要求15に対し宣言20もSourceは受ける。宣言長・要求容量・実展開長を同じものとして切捨て/補完/一致要求を行わず、native予算とtyped value検査の責務を分ける。欠損/過大frameのnative保証は別に必要。

- L7: `research/definition-live-source.json`。標準3commandのSource Command.getXMLとdirect QCDRCMDD size/fullの結果を2fresh接続でRAM内照合し全一致。size照会returned0、availableは5546/3842/3466、本取得returned5538/3834/3458、Source同様available+8を指定した受信域5554/3850/3474。今回available=XML bytes+8、returned=XML bytesであり、fieldを同じ意味と推測しない。全XMLはDOCTYPE無し、Parm/Qual/Elem/SpcVal/Valueを実際に含む。生XML/command識別子以外の実識別子は保存しない。
- F19: 実ACS `PcmlDocNode.getUsage`のinheritは親を辿る。~~最上位既定はinputoutput~~（子04 D8で撤回: 実際のPcmlDocumentのnoarg構築ではroot usageは0のまま。全省略の子は0となることを2fresh JVMで確認）。`resolveRelativeNode`は親のqualified nameへ参照名を付けて順に外側scopeを検索する。struct参照はこのresolverを使わず、SAX augmentTreeの文書全体の完全名exact検索である（子04 D8）。`PcmlProgram.callProgram`はVRMで対応しない引数を除いて送信し、parseorderは返却引数を解釈する順序だけを変える。正常programとservice-programで同じ子layoutを使用し、service-programはPCML層に別途7引数制約もある。一般service-programの248制約と同一ではない。
- F20: 実ACS `PcmlDataValues.byteLength/getValueClass`と`PcmlDocument.getConverter`はpacked長=floor(digits/2)+1、zoned=digits、int precision16/32/64でunsigned、それ以外の規定precisionでsigned。浮動小数点4/8、byteはraw array。decimalはBigDecimal、unsigned64はBigIntegerを使い、JSのdouble精度へ落としていない。ACS raw packed/zoned constructorは1..63桁、PCML checkAttributesは1..31桁と層が異なる。
- N6: `research/program-value-facts.json`。raw decimal60条件/符号nibble32条件/float32 8条件を2fresh JVMで測り一致。decimalは余分なscaleや桁overflowを拒否、正符号F/負Dをencodeし、decodeはA/C/E/F正、B/D負を受ける。Float32は負zero・infinity・subnormalのbitsを保つが2つの非標準NaN payloadは7FC00000へ正規化された。nativeでNaN raw bitsを保持する場合の違いは実測根拠を明示し、暗黙double変換やdecimal丸めを加えない。
- F21: IBM公式[CL文字列](https://www.ibm.com/docs/en/i/7.4.0?topic=values-character-strings)は引用内の隣接apostrophe2個を1文字と数え、[文字集合](https://www.ibm.com/docs/kk/i/7.4.0?topic=values-character-sets)は非引用の小文字を通常uppercase、引用内やCASE(*MIXED)は維持すると定義する。構築APIで文字列・特殊値・名前・数値・qualifier/listを型で分け、引用だけでname/構文要件まで満たすと推測しない。

- N7: `research/pcml-layout-facts.json`。15個のsynthetic layoutを2fresh JVMで測り一致。literal count省略/0/1はscalar1個、literal3は3個だが、参照countの値0は0個。byte長0のSource getOutputsizeは32、count3でも32となる。これらをparse受理だけから通常の「長さ×count」と推測しない。nativeで拒否する境界を選ぶ場合は未対応として明示し、別の意味で黙って実行しない。

- L8: `research/program-wire-live-source.json`はloopbackのsignon/command proxyで実ACSの数値構造だけを採取し、同じhelperのread-only成功/意図したcommand拒否を2fresh接続で反復した。属性request34/template14/correlation1/clientCCSID13488/version1/末尾u16=0、reply36/template16/RC0/serverCCSID273/DS11/correlation1。最初のprogram replyはcount2、CP1103の出力2record（宣言128/body86/usage12と宣言8/body4/usage13）。command拒否はRC1024/count2/CP1107が2record。header/countはreply種別で意味が異なる。
- L9: proxy初期試験はframe0で失敗し、設定順を訂正した。実ACS `AS400.setServicePort`はchooseImplを呼ぶため、後からsetCcsid/setThreadUsed等を変更するとpropertiesFrozenで失敗する。全propertiesを先に設定し、service portを最後に指定した最終試験は成功。proxyではCCSID37を明示した条件であり、通常経路の自動CCSID選択の検証と混同しない。先行失敗はwire-proxy-initial-failure/configuration-failure receiptに残す。
- P1: リポジトリ外のown scratch XML prototypeはquick-xml0.42.0/default-features=[]でoffline compileし、12構造条件全成功。doctype/unknown entity/重複attribute/複数root/不一致end/UTF16宣言/禁止control/CDATA/PI/未知tagの拒否をcaller側で明示した。初回compileは旧版を想起したbyte QName想定で失敗し、実0.42.0のQName/attribute/Textがstrを返すAPIへ直した。これは製品parser/PCML grammarやWindows実機の合格ではない。
- A10: quick-xml `reader/state.rs::emit_start`はtag nameを内部Stringへコピーする。slice Readerだから全ての内部コピーが消去されるとは主張できない。本文/値のown owner消去と、parser/allocator/OS/callerコピーの保証限界を分け、attribute unescapeで作る値はnative側で消去所有へ収束させる。

- L10: L8のcommand拒否CP1107を数値field幅だけ追加観測した。両接続とも各recordは26個のu32長付きfieldを持ち、record末尾まで過不足無し。固定幅prefixは4/7/2/4/10/10/10/10/10/6/12/4/7/6/10/4/1/1/4/4/9/4/4、その後data/text/helpが可変。job/user/date/textはRAMから持ち帰らない。実ACS parseMessagesの26field順と一致する。

## 実現性 / リスクと完了範囲

原典constructor/codecをJava無しで再現するための合成数値表と、native clientへ結線後に再実行できる安全なliveルートを確保した。Linux/WindowsのH1 client/compiled probe基盤はdeliver済み（339ba7e、`docs/reference/native-hostserver-client.md`）。本workのnative business/PCML/XML追加は未実装で、両OSの型検査/試験/Node無し/起動回帰をcoding/testで別に行う。Mac実機は無く未確認を維持する。

要確認を推測で埋めない項目: command属性request末尾u16の意味、未観測のDS/host VRM全組合せを実機で受理するか、REMOVE返却keyの意味、未来のmessage/PCML/CDML拡張、host procedure固有の業務上の成功、cancel後のremote完了。これらはraw保持/明示unsupported/完了不明といったnative設計の境界で扱う。全message payload/host identifiers、vendor source/DTD、secretを回帰fixtureへ入れない。

設計へ渡す判断点: pure moduleと任意clientの入口、Connectionに保持すべきVRM/DS/CCSID、通常counterの属性交換、RLEの宣言長と実長、63桁raw decimalと31桁PCML、PCML literal0/ref0とlength0、型を分けたCL引用/qualifier/list、接続内だけのdefinition reuseと明示refresh、QMHRCVMのbounded wait/action/key validity、所有する値とparser内部コピーの消去保証限界、期限と取消後の会話close。全て新規native契約とし旧Node表現へ適合させない。
