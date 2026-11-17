# 決定記録

## D1: 親T3の凍結scopeだけを具体化する
- 背景: 子02は9cf80a8で正式test/reviewとlocal meta commitを完了し、親tasks T2を同期、CLI cursorは本子へ進んだ
- 決定: bounded共通XML、CDML tree/typed CL、QCDRCMDD二往復と接続内snapshot、QMHRCVM/RCVM0200/選択・待ち・処置を既存guardへ結ぶ。要件/設計を複製せず再分割しない。PCML、新probe、実機統合、HTTP/MCP/UIは後続に残す
- 根拠: parent tasks T3、design command definition/非program queue、architecture C6/C7/C9。rootが実ACS Command.refreshXML、MessageQueue.receive、ErrorCodeParameter defaultとquick-xml0.42.0現物を開き直した
- 具体化: QCDRCMDDのerrorは4zeroのInput、固定format文字はCCSID37。QMHRCVM既定errorは4zero Input＋Output8（初期provided8を創作しない）、固定selector/action/RCVM0200もSourceの37byte値。serviceのOutput8とは別であり汎用initializerへ統一しない
- 方針: 原典/実機/OS/Cargo/工程/commitはroot、内部author/独立点検だけ委譲する。各taskは検証/点検/strict/local commit/clean後に次へ進み、ユーザー確認が必須な事案以外で停止しない

## D2: 取得後の構築拒否を「未通信のInput error」にしない
- 背景: Refreshは定義を取得して初めて定義固有の制約を検査できる。一方、既存OperationError::Inputは通信もcounter消費も無いことを表す
- 決定: 一般入力の事前拒否と、取得後のXML/定義/CL構築失敗を分ける。後者は有効なterminal replyを保持する複合結果のtyped failureとして公開し、取得のraw reply・cached表示・接続dispositionを残す。取得と構築と任意のCL送信は一つのguard/deadline内に置く
- 理由・代替案: 取得済みsnapshotだけを別APIで実行する案ではRefresh既定の複合操作を満たせない。public call_programを2回呼ぶ案ではsize/full間の取消guardが切れる。どちらも採らない
- 影響: 二回目の準備/サイズ変更/parse/buildの失敗で自動再取得やCL送信を行わない。有効な先行replyがあっても後続wire破損・取消はConversation/Closedとし、最終要求のdeliveryを過去の受信で底上げしない

## D3: 実機の構造事実を合成fixtureの起点にし、未知条件を補完しない
- 背景: rootは実ACS Command.refreshXML/MessageQueue.receive/ErrorCodeParameterを再読し、標準3commandのSource getXML/direct size/fullを別接続2反復でRAM内照合した
- 決定: verification/source-definition-schema.jsonへtag/attribute名・親子edge・閉じた型/数値metadataだけを記録する。本文/Prompt/host固有識別子は保持しない。実際のrootはQcdCLCmd→Cmd、TypeはCHAR/NAME/QUAL/ELEM/INT2/INT4を含み、値集合のcontainerはSpcVal/SngVal/Values→Valueである。未知の検証条件やDep/DepParmはraw treeへ保持し、未実装の制約を持つ定義をbuild成功へ変えない
- 理由・代替案: 独自の単純化したXMLだけで試験すると、実定義のcontainer/attribute名を取り違える。vendor本文をfixtureにする代わりに独自の合成値を使う
- 影響: 親research L7の数値を変更しない。今回の追加は構造照合だけでnative consumer/CL実行の合格ではない。既知条件の意味を推測で増やさず必要時はrootが原典を確認する

## D4: queueの非reply keyと待ち時間を独立検査する
- 背景: rootがIBM公式QMHRCVMのWait time/RCVM0200表も確認した。対象native selectorはReplyを含まない
- 決定: key指定（Bytes4/Beginning）の場合はNoWaitだけを受理する。Next/PreviousのBeginningは明示zero4を送り、Absentの空白4と混同しない。固定176内の127/131は非整列i32、144/148はCCSID、152/156・160/164・168/172は各returned/availableとして保持する
- 理由・代替案: key指定時のwaitを暗黙無視させるとcallerが依頼した待ちを提供したように見える。Sourceの簡略高位decodeだけでは省略されるfieldがあるため、公式の配置事実も使い全rawを残す
- 影響: Source既定error初期値Input4zero/Output8はD1を維持する。参考: https://www.ibm.com/docs/ja/i/7.4.0?topic=ssw_ibm_i_74%2Fapis%2FQmhrcvm.html （Wait time / RCVM0200 Format）。実機のkey/action/wait既存2反復は親research L4/L5、今回追加の全組合せは通常合成peerで検証する

## D5: XMLの原文保持とsemantic空白処理を分ける
- 背景: T1の読解中にliteral whitespaceとcharacter referenceの区別が未具体化だと分かった。アンカーP1だけでは意味が閉じず、rootがXML1.0原文と実ACS PcmlSAXParserのSAX使用を追加確認した（coding unplanned lookup 1）
- 決定: raw XMLは変更せず、decoded attributeはXML1.0のCDATA属性としてliteral TAB/LF/CRをspace、CRLFを一つのspaceへ正規化する。decoded textはliteral CRLF/CRをLFへ。numeric referenceのTAB/LF/CRはその文字を保持し、trim/collapseやNEL変換を加えない。count/emitは同じ規則を使う
- 理由・代替案: rawどおりのattribute値をsemanticへ渡す案ではSAXを使うACSと異なる。rootがown synthetic入力をJDK SAXと実ACS ProgramCallDocument(SOURCE_PCML)へ与え、属性期待値一致を2fresh JVMで確認した。text EOLはJDK SAXだけの観測でありACS body値公開の合格にしない
- 影響: XML normalizationとstrict CCSID textのlossless規則を混同しない。出所: https://www.w3.org/TR/xml/#sec-line-ends と https://www.w3.org/TR/xml/#AVNormalize 、実ACS PcmlSAXParser constructor/startElement。verification/source-xml-whitespace.jsonは合成入力のbooleanのみ

## D6: 追加DTD読取の未確認を残す
- 背景: QCDRCMDD公式が示す標準public DTDパスをACS IFSFileInputStreamでread-only参照し、宣言名だけの抽出を試みた
- 決定: 初回の抽出は失敗、phaseだけを加えた再実行ではread通過後のparse_declarations失敗/接続local close成功を確認した。完全DTD本文はRAM外へ出していない。DTDの宣言内容/失敗原因は未確認とし、D3の成功した実CDML構造観測を置き換えない
- 理由・代替案: 読めたbytesがあることを正しいencoding/grammarの解析成功と推測しない。失敗時の外部error本文を記録しない
- 影響: T1通常試験やACS whitespace合成観測はこのDTDへ依存しない。T2で未知metadataを推測実装せず必要時にrootが確認する。native IFS実装/実行成功として数えない

### D6追加観測
- scratch SAXのEntityResolver2四引数入口も同じRAM resolverへ結んで再実行したが、parse_declarations失敗/local close成功のままだった。DTD宣言や原因を推測して採用しない。変更はscratch observerだけで製品コードには無い

## D7: T1の所有・二段階検査と両OS検証を確定する
- 背景: T1のみ内部authorへ委譲し、rootが独立oracle4test・一次事実照合・全実行を所有した。authorはCargo/fmt/工程/台帳/commitを実行していない
- 決定: Documentはraw SecretBytes、index/range node/attribute arena、単一semantic SecretBytesを所有する。固定stack32/attribute range64で先に全syntax/dimension/展開を数え、raw+metadata+semanticのTotalBytesを課金してからnative領域を確保する。同じwalkerでemitし、UTF8 scalar一時領域も消去する。XML bytes/nodes/depth/expandedは文書、attributesはelement単位、Totalは渡されたBudgetの累積を検査する
- 理由・代替案: 生XMLをStringへcloneする案、quick-xmlの汎用unescapeが作る通常Stringを保持する案は採らない。原文の秘密値/未知metadataはraw内、semantic値だけ別消去領域へ置く。quick-xml内部copy/allocator/caller/OS/registerは保証外と明記する
- 影響: rootのoffline checkは既存lockへhostserver→quick-xmlの辺1行だけ追加し、package更新無し。通常8+独立oracle4の12test追加。Linux/Windowsともpure125/client197/compiled Node無し197、clippy・examples合格。Linuxworkspace client check/fmtとpure依存treeも成功、quick-xmlの通常依存はmemchrだけ。13変異を全てbehavioral failureで検出、source復元後8+4/fmt再成功。独立T1 R1は0件。codingの追加一次lookupはD5の1、失敗/未確認はD6のまま保持する。親のnative live/PCML/GUI統合を完了にしない

## D8: T2の追加構造観測とCHOICEの過去前提を訂正する
- 背景: T1は5b0dabdで検証/独立点検/strict/local commitとcleanを確認した。T2のLen/DEC metadataを推測で決めないためrootが標準4commandへ観測を拡張した（T2 unplanned lookup 1、coding累計2）。実ACS Command.getXML→refreshXML(true)と直接CMDD0100 size/fullを2fresh接続でRAM内比較し全一致
- 決定: source-definition-schema-t2.jsonへ安全な構造/閉じたmetadataだけ追加し、Lenの3.1/4.1/5.3等の表記、DEC/DATE/PNAMEの存在、Elem/Elem・Elem/Qual、ChoicePgmText/ChoicePgmValuesを保持対象へ反映する。DEC以外の未知型・未知検証条件はraw保存し、build対応を勝手に増やさない
- 理由・代替案: CMDD0100でもChoicePgmText/ChoicePgmValuesが実際に返った。IBM公式QCDRCMDD Usage NotesはCHOICE(*PGM)のprogram呼出しをAPIの挙動として記し、0100を例外にしていない。CMDD0200を避ければ無副作用という含意は撤回し親D12/designを同期した。出所: https://www.ibm.com/docs/en/i/7.6.0?topic=q-retrieve-command-definition-qcdrcmdd 。実際の呼出し数/副作用をtapや計数で実測したわけではない
- 影響: nativeはCMDD0100の明示取得と2往復だけ。追加CHOICE要求/外部XML探索/IFS出力/暗黙retry/background取得無し、同じguard/取消/完了不明を維持する。定義取得をpure/無副作用とは説明しない。D6のDTD抽出はfile CCSIDに基づく変換/roundtrip確認を加えたscratch再試行でも同phase失敗で未確認のまま、grammarの根拠へ昇格しない

## D9: metadata欠落を補完せず、名前の単一validatorを使う
- 背景: T2 authorの具体化時、INT2/INT4にもLen必須か・Caseのexact属性名/値は何かが確定していなかった。rootは標準5commandのACS/direct二経路×2freshを追加観測し、source-definition-metadata-t2.jsonへType×Lenだけを記録した。DECは3.1/4.1/5.3/6.3/7.4、CHAR/NAME/PNAMEは整数Lenを持ち、今回INT2/INT4/DATEにはLenを観測しなかった。Case/CASEも今回未観測
- 決定: CmdName/CmdLib、Parm Kwd/Type、Qual/Elem Typeをnative treeの最低識別として必須にし、CCSID/Min/Max/LenはOptionで保持する。present known値は厳格に検査するが、省略時の値は創作しない。Caseのexact綴り/値は未確認のまま未知metadataとして保持し、必要なbuildはUnsupportedへ送れるようにする
- 理由・代替案: leaf全てへLen必須/既定値を押し付ける案は実例に反する。名前検査は既存ObjectName::newのpredicateをpub(crate)借用validatorへ最小抽出し、definitionから複製せず使う。rootがnames.rs現物を再読し追加箇所を承認、T2対象を補足した
- 影響: 借用validatorのための追加探索をT2で1件追加（T2合計2、coding累計3）。public ObjectName挙動/所有/grammarは変えず既存名前回帰も検証する。Caseの未確認を「省略ならUPPER」等で埋めず、T3で既知metadataとhostが担う制約の境界を明示する

## D10: Lenの構文情報を型固有の許容範囲と混同しない
- 背景: T2の初案はgeneric Lenへunits>0/scale<=unitsをparse条件としていたが、この意味は全ての未知Typeの属性へ一般化できない
- 決定: generic descriptorはu32/digits.scaleという構文・overflowを検査して保持し、型固有の範囲はT3のbuild admissionへ分ける。未知TypeのLen表現もrawへ保持し、解釈できないものは既知widthに見せない。Case/CASEの綴り/値はD9のまま未確認
- 理由・代替案: 将来型にLen0等が来たとき既知char/decimalの規則を押し付けると未知metadataを失う。parse成功は型/CL対応の宣言ではない。source DTD抽出の追加診断では標準file CCSID437・SAXParseException/parse_declarations・close成功を確認したが、byte-stream XML decoderでの再試行でも失敗し、宣言内容/原因は未確認のまま採用しない
- 影響: rootの内部読解でkeywordの全node反復による二次時間も見つけ、bounded numeric indexとsort/隣接比較へ変更するようauthorへ戻した。追加領域は確保前に課金し、name/value文字列を複製しない。これはtaskcheck前のauthor/root実装調整であり独立指摘件数には混ぜない

## D11: CmdLibはliteral名前だけではない
- 背景: T2 author freeze後、rootはlibrary-list selectorの返却形を実機へ確認した。実ACS QSYSObjectPathName(*LIBL)/Command.getXMLとdirect CMDD0100の二経路を2fresh接続でRAM内比較し全一致、CmdLibは__LIBLだった。source-definition-selector-t2.jsonへ閉じたenumだけを記録した
- 決定: ~~D9のCmdLibも必ずnative literal名として検査する~~という適用を撤回し、~~正典で確認した__LIBLだけをCommandLibraryKind::LibraryListへ分類する~~（当時の対応。D23でCurrentを追加）。literalには既存borrow validatorを適用し、raw spellingは変更しない。後続builderはkindから*LIBLを構文として生成し、__LIBLをliteral名として送らない
- 理由・代替案: Source tokenを拒否する案、underscore名を一般的に許す案、raw文字列を上書きする案はいずれも採らない。通常ObjectNameのgrammarを緩めず、protocol表現とnative型を分ける。~~*CURLIBでのCDML返却形は今回未確認であり~~（D23で実測確定）、未観測の別名を創作して受け入れない
- 影響: rootが初回Linux検証後に最小修正と独立selector oracle1testを追加した。初回はpure成功後、clippy collapsible_if1で停止した事実を保持し、修正後に行列を再実行する。T2の追加lookupはselector表現1を加えて3、coding累計4。これはtaskcheck前のroot一次照合であり独立指摘へ加算しない

## D12: 未知subtree内の既知綴りへ権限を与えない
- 背景: rootの内部点検で、未知metadataの下にCmd/Parm/Valueという綴りがあると通常の必須属性検査やcommand数へ昇格する経路を見つけた
- 決定: 未知ancestorを持つelementはtyped分類でもUnknownとしてrawへ残し、文字textはTextのまま保持する。direct root Cmdとその既知構造だけを解釈し、opaque内の同名keywordを通常scopeへ加えない。元XMLと未知属性は失わない
- 理由・代替案: 未来metadataを現行commandへ誤認する案、未知subtreeの内容を捨てる案を採らない。ancestor検査は既に検査済みdepth32内で無確保、重複keywordの全node反復には戻さない
- 影響: root独立oracleへ、必須属性の無いCmd/Parm/Valueを含む未知subtreeの保持と通常command/keyword不変を追加した。これは内部設計整合の修正で一次追加探索はなく、coding累計4を維持。変更後の両OS行列を最終結果とする

## D13: T2の検証と後続CLへの境界を確定する
- 背景: 内部authorの通常9testにroot oracle2を加え、metadata/名前/selector/unknown scopeの所有を確認した。rootはT1のsource XML ownerを再利用し、name predicateは単一関数へ抽出した
- 決定: Linux/Windowsはpure136/client208、同24 compiled Node無し208、両構成examples/clippy、Linux fmt/pure/workspace client checkを成功とする。独立T2 R1は0件。15変異をbehavioral failureで全検出し、2source復元後にdefinition9/oracle2/shared values13/fmtを再成功した
- 理由・代替案: 初回clippy失敗を成功へ混ぜずt2-initial-check.jsonへ保持した。追加arenaと一時keyword indexだけをBudgetへ課金し、Document/raw/semanticを複製しない。numeric不正/既知topologyは追加領域確保前に拒否し、duplicate判定の一時indexは先課金・refund無しと明示する
- 影響: raw/tree/数値metadataのparse成功はCL対応・全host validationの成功ではない。T3は全既知/未知構造とvalidation metadataを必ず点検し、Case/CASEの未確認、DATE/PNAME等のbuild対応、Min/Max/Len欠落・型固有範囲を黙って補完しない。CmdLib selectorはkindで生成し、*CURLIBの返却形は未確認。T4/T5のRPC/guard/cacheと親のnative live/統合はまだ完了でない

## D14: T3は秘密を所有する閉じた値と構文位置を分ける
- 背景: T2はfaf5cf2で検証/独立点検/strict/local commitとcleanを確認した。次は親T3内のCL builderであり、RPC/clientへまだ結ばない
- 決定: Text/Name/Special/Integer/Decimal/Qualified/List/Elementsをnative型で分け、文字列と構築結果は消去owner、Debug/errorは固定、raw syntax入口は置かない。再帰値はprivate構造/検査済みconstructor等で所有/drop自体の深さも有界にし、通信前検査だけで無制限再帰dropを残さない
- 理由・代替案: 公開の無制限recursive enumや、Stringを受けて失敗してから消去ownerへ移す案は採らない。入力取得時点から所有し、constructor/計数/emit/失敗で保持と消去を統一する。keyword wrapperとnested list/mixed elementの括弧を構文位置で区別し、単純listへ余分な括弧を足さない
- 影響: rootはIBM公式CL coding rules/list/character strings/QCMDEXCの原文を読み、listの最大括弧深さ3・単一引用符二重化・quoted/unquoted caseの区別を確認した。Source/実機の修飾順序/CASE/selector構文は追加確認中であり、未確定を生成コードへ埋めない。root一次facts後、内部authorとroot検証/独立点検/strict/local commitの分担を維持する

## D15: CLのvalue域・metadata順序と表現を原典へ合わせる
- 背景: rootが実ACS getXML/getXMLExtendedとdirect CMDD0100/0200を標準3command×2formatの6case、各二経路×2freshでRAM比較した。Sourceだけの研究であり、nativeへ0200要求を追加しない
- 決定: 0100はDTDVersion1.0/Case無し、0200は2.0/exact Case=MONO又はMIXEDだった。native builderはv1だけ、Case欠落を補完せずquoted textを保持する。明示Caseの既知値は分類できてもv2構築対応にはしない。Qualはobject→libraryのmetadata順とCL左→右順を分け、provided componentsを逆順で検査して、未指定defaultを挿入しない
- 理由・代替案: IBM公式PARMの原文も読み、CL *NAMEはobject/keyword名とは別の最大256/period許可域だと確認した。~~ClValue NameにもObjectName<=10を流用する~~というrootの初期指示を撤回し、値専用validatorへ分ける。対象command/library/keywordの既存厳密grammarは不変。CL DECの上限24桁/9小数とinteger Lenのscale0はprogram Decimal63とは別に検査する。CHARは初期job-coded byte長、parameter CCSID/UTF16指定は未対応として保持する
- 影響: Raw/Prompt/実識別子を追跡せずsource-cl-metadata-t3.jsonへ閉じたversion/Case/bool/数値だけを記録。情報/非active属性は明示分類し、未知global validationはUnsupported。ChoicePgmValuesはprompt情報でRstd許可値へ混ぜない。出所: https://www.ibm.com/docs/en/i/7.6.0?topic=p-parameter-definition と https://www.ibm.com/docs/en/i/7.5.0?topic=commands-cl-command-coding-rules

## D16: CLI library selector・引用・混合値・controlsを二経路で確かめる
- 背景: 最初のsource observerはsystem library listの先頭をQSYSだとするguardで停止し、空白paddingだけを除く再実行でも停止した。実際の先頭値/原因を推測せず、Command.refreshCommandInfoと公式QCDRCMDIの18byte offsetを読み、同じ標準commandへ解決されることを直接metadataで確かめるguardへ改めた
- 決定: 解決先QSYSを確認後のQSYS/CHKOBJ及び*LIBL/CHKOBJは、ACS CommandCallとQCMDEXC ProgramCallの二経路×2freshで成功。__LIBLはkindから*LIBL/NAMEを生成する。scratchのQCDRCMDI追加確認をnative取得の2往復へ持ち込まない
- 理由・代替案: own QTEMP2queueをknown absence/create成功/same job/cleanup＋absenceで管理し、SIZE(3 1 *NOMAX)の混合tupleと複数qualified destinationを両経路で検証した。小文字/apostrophe/括弧、TAB/LF/CR/U+0001/DELの6独立literal caseは各経路×2freshでaccepted/message-present/exact一致、複数宛先は各1件一致。SNDMSG MSGのAlwUnprt YESも原典metadataで確認した。全body/装置/job識別子はRAM内だけ
- 影響: NUL以外を一般control拒否しない。YESはstrict codec成功なら保持、NOは公式byte規則を確定SBCSだけへ適用し、UTF/DBCS NOは未確認Unsupported、missingで曖昧controlもUnsupported。NOを実機で測ったという主張はしない。全queueの削除/不在とlocal closeが成功。source-cl-library/grammar-t3.jsonにboolean/件数だけを保持。最初のmetadata observerはnumeric defaultだけの仮定で失敗し、閉じたspecial defaultを扱った再測定を正式値とした。出所: https://www.ibm.com/docs/en/i/7.4.0?topic=ssw_ibm_i_74%2Fapis%2Fqcmdexc.html と https://www.ibm.com/docs/en/i/7.5.0?topic=q-retrieve-command-information-qcdrcmdi

## D17: T3の追加探索と前後走査の共有を隠さない
- 背景: F21は引用とcaseの一般則までで、T3実装を閉じるには追加の原典/実機と共有ownerの具体化が必要だった
- 決定: T3 unplanned lookupは、Qual順・library selector構文・Case/format差・CL NAME域・CL numeric域・unprintable制約・list括弧/深さ・info/inactive metadata・XML前後走査anchor追加の9件。T1の1/T2の3と合わせcoding累計13として最終工程で記録する。単なる同じ疑問の再測定やscratch observer修正を別探索へ膨らませない
- 理由・代替案: Qualの逆照合をnth反復で二次時間にしないため、xml::NodesとDefinitionNodesへDoubleEndedIteratorを最小追加し、同じnext/endとparent predicateを共有した。rootの独立oracleが子孫filterとmixed front/backの重複/漏れを反証する。decimal_shapeも既存ownerをcrate-private共用し精度計算を複製しない
- 影響: T3対象へXML ownerを補足。String/integerはconstructor入口から消去owner、再帰kindはprivate/深さ32、count/emitは同walker、CL括弧深さ3を別検査する。FullYES/未知validation等はUnsupportedとして残す。authorはsource/Cargo/fmt/工程/commitを所有せず、rootがfreeze後に通常検証と独立点検を行う

## D18: T3の検証結果と実CDMLの対応境界を分ける
- 背景: 通常14 CL testとrootのXML前後走査oracle1を追加した。最初のLinux行列はfmt checkで失敗し、追加fmt後に全行列を再実行した。未対応条件を無視して構築できるという誤読を避けるため、実ACSの標準command XMLもRAM pipeでnative pure parser/builderへ渡した
- 決定: Linux/Windowsともpure151/client223/compiled Node無し223、example/clippy成功、Linux workspace client check/fmt成功。production sourceが同じ行列を採用し、変異後のtestだけの補強を含めCL14/XML oracle5を両OSで再実行、fmt再成功。14変異は最終全件behavioral failureで検出し完全復元した。最初の未知keyword変異は生存し、必須不足との交絡を分離するassertを追加した。最初から全検出したとは記さない
- 理由・代替案: 未知dependency/range metadataを含む標準3sampleは各2freshでparse成功/build Unsupportedだった。これを利用可能と数えない。一方、単純な標準commandは実ACS getXMLとdirect CMDD0100が2freshでRAM一致し、native parse/buildも独立literalの完全修飾CLへ一致した。raw XML/本文/接続識別子は保存せず、scopeとbooleanだけをcl-t3.jsonへ残す。native取得/送信/host実行の試験ではない
- 影響: 独立点検R1/R2は0件。R2はroot mutationを受けたtest補強のみ、productコードはR1後不変。親のnative実機/PCML/Session/UI統合・未知条件の対応は未完了のまま。T3の既存予算/所有/型/構文契約を検証した範囲で完了し、T4へ進む

## D19: T4の変化検査と借用境界を具体化する
- 背景: rootがparent designのcommand definition節と実ACS Command.refreshXML、IBM公式QCDRCMDDのreceiver/DEST0100/returned記述を開き直した。authorはsize/full availableの単純一致を要求してよいかと、既存Outputの展開済みprefix借用について停止し確認した
- 決定: ChangedDefinitionは定義変化で本取得のreceiverが再度不足した場合とし、availableの不一致だけでは拒否しない。縮小や準備済領域へ収まる増加は、全寸法/返却領域/完全UTF8の検査に成功すれば受理する。二往復のatomic snapshotという保証を創作しない。T4の終端検査はUTF8 scalar/checked領域まで、XMLのwell-formednessはT5へ残し、末尾文字要件・trim・NUL除去を追加しない
- 理由・代替案: 実ACSは最初8、available+8の本取得、offset8のreturnedを解釈する。実測L7のavailable=XMLbytes+8/returned=XMLbytesを同じ長さ扱いしない。Outputはcompressedのwire bodyとexpanded ownerを別に持つため、既存ownerのstored prefixだけを借りる最小helperを追加する。unknown interpretationをborrow成功へしない。headerのlogical zeroは固定stackへ補完できるが、XML本文をvirtual zeroで合成せずstored内へ限定する
- 影響: T4対象にwire::Outputの借用helperを補足する。追加owner探索はT4 unplanned lookup 1、coding累計14。両raw replyを保持し、typed拒否を未通信Inputへしない。取得APIが行い得るCHOICEPGMと取消の完了不明はD8/D2を維持する。出所: https://www.ibm.com/docs/en/i/7.6.0?topic=q-retrieve-command-definition-qcdrcmdd

## D20: 収まるreceiver内の未返却CDMLを部分成功にしない
- 背景: T4 R1は0件、初回Linux pure161/client233/Node無し233を通過した後、rootの追加境界確認でfirst available12/full available16/returned4と本文だけを渡すと成功することを発見した。capacity20へ収まるが、full headerが示す全CDMLと返却本文が一致しない。独立testを先に足し旧実装でbehavioral failureを確認した
- 決定: full内でreturned>0かつavailableがcapacityへ収まる場合も、returned+8とavailableが一致しなければInvalidDimensionsを返し両rawを保持する。first/full availableの同一性は要求せず、整合したfit増減を許可するD19は不変。未返却データを補完したり第三要求を送ったりしない
- 理由・代替案: 実ACS/実測L7のbody-only returnedとheader-inclusive available、及びIBM公式QCDRCMDDの全CDML返却または本文無しという契約を組み合わせる。hostが不正headerを返した実測ではなく、通常literal回帰の反証である。rootの検出を独立指摘へ数えない
- 影響: R2はこの1規則と追加testを新規として独立点検し0件。修正後sourceで両OS行列を検証し、修正前の初回行列は採用根拠と区別して残す。XML grammar検査・cache・実通信の責務はT5を維持する

## D21: T4を検証・独立点検済みのpure入口として確定する
- 背景: authorの通常8testにrootの固定37/target別CCSID・unknown prefix oracle2とD20の反証1を加えた。全差分をfreezeしてrootが実行した
- 決定: 最終Linux/Windowsはpure162/client234/compiled Node無し234、必要examples/clippy合格、Linux fmt/pure check/workspace client check成功。12変異を全てbehavioral failureで検出し完全復元、通常9＋oracle2を両OSで再成功、fmt再成功。R1/R2独立点検0件、差分/strict/秘密検査後にT4をlocal commitする
- 理由・代替案: 新規typed結果はraw replyを置き換えず、受信済み後の拒否/予算失敗も原文を保持する。Output borrowは既存展開ownerのlifetimeへ結び、wire body/actual/declared/virtual suffixを区別する。refusalとtyped errorを未通信の失敗へ丸めない
- 影響: verification/retrieval-t4.jsonにsource hashと範囲を固定する。これはpure二段階planの検証でありnative取得の実機統合、XMLgrammar/cache/一つの取消guardはT5、親の全受入れ基準判定は後続へ残す。追加lookupはD19の1だけ、coding累計14

## D22: T5のXML copyも同じ事前計数・課金kernelへ通す
- 背景: T4は両raw replyからXMLを借りる。T5でrawを保持したまま接続内snapshotを所有するには追加XML ownerが必要だが、無予算のto_vec後にDocument::parseを呼ぶと確保前検査を満たせない。rootがDocument::parseと全CommandClient/OperationGuard APIを現物で確認した
- 決定: crate内限定の借用入力parse入口を追加し、既存parseと同じsyntax/dimension count・raw/metadata/semantic costの事前課金・reserve/emit kernelを共有する。copy分のraw costは一度だけ計上する。公開parseの意味を変えず、unknown grammarを受理する別parserを作らない。通常操作もprepareからdecodeまで同じBudgetを保持し、複合要求では二往復とCL/typed全体を累積させる
- 理由・代替案: raw返信を捨ててsnapshotだけ残す案はD2に反する。全XMLを多重cloneする案は秘匿/予算の所有を曖昧にする。cacheはReadyCommand内に限定し最大件数/総XML量、exact requested target/host条件、既定Refresh/明示ReuseSnapshot、business送信直前の共通invalidateを維持する
- 影響: T5対象へxml::Documentの内部kernel共有と関連回帰を補足する。これはT5 unplanned lookup 1、coding累計15。その他公開型/返却stageの具体化はauthorの内部案を確認し記録する。cached-onlyの結果へhost受信済みというdeliveryを創作しない

## D23: Current-libraryの返却形を実測し、取得とCL構築を分ける
- 背景: T5のexact requested target照合で*CURLIBの返却形が必要になった。rootは実ACS Job.getCurrentLibrary/ProgramCall.getServerJobのbytecodeと公式CHGCURLIBを確認し、専有Command jobの元libraryをRAMへ保存してQSYSへ変更、元へ復元/read-backする観測器を作った。接続先/元library/job/XML/本文は保存しない
- 決定: 2fresh JVMそれぞれでACS getXMLとdirect QCDRCMDDがRAM一致し、CmdLibはexact *CURLIBだった。D11の未確認/唯一selectorという現在の適用を撤回し、CommandLibraryKind::Currentを追加してraw spellingを保持する。__CURLIB等の未観測aliasは受理しない。T5はCurrent取得/照合/cache可能とする
- 理由・代替案: 同じjobでcurrent libraryがQSYSのまま、literal QSYS/CHKOBJのCommandCall/QCMDEXCは成功し、*CURLIB/CHKOBJは両経路とも拒否された（各2fresh）。本観測を一般的なCL grammar全ての断言へ広げず、native builderではCurrent targetをUnsupportedにする。裸名/*LIBL/別literalへのfallbackは実行対象を変え得るため採らない。最初の観測器はCL両経路成功を必須にして失敗したが、restore/closeは成功。成功/拒否を独立boolで測る修正版を正式値とする
- 影響: definition/clの最小変更と独立oracleをT5対象へ補足。source-current-library-t5.jsonに二経路/反復/元設定復元/local closeのbooleanだけを保持する。rootが一次資料/実機を所有、authorのclient/XML変更と非重複、全Cargo/fmtはauthor freeze後とする。Current selector追加探索をT5で1加え、T5合計2/coding累計16。出所: https://www.ibm.com/docs/en/i/7.4.0?topic=c-change-current-library 、実ACS Command.refreshXML/ProgramCall.getServerJob/Job.getCurrentLibrary

## D24: T5の公開結果と閉じたphaseの対応を具体化する
- 背景: authorの内部案をrootが確認した。既存Phaseの閉じたmatchを持つhostserver_client_probeも同期しなければ新しいDefinition phaseを追加できず、当初T5 anchorからの追加探索が必要だった
- 決定: retrieve_definition/run_definedは既定Refresh、policy付き版だけ明示ReuseSnapshotを許可する。ReuseSnapshotはhit時だけ再利用、miss時は通常取得へ進みcached=false/rawありで示す。cached-onlyはNotSent、取得後のXML/target/build/予算拒否はraw keeperを持つtyped result、後続CLが実際に送られればその最後のdelivery/dispositionを使う。全段階を同guard/絶対期限内へ置く
- 理由・代替案: 独立したpublic call_programを重ねる案は途中取消のownerを切ってしまう。guardへBudgetを渡して全prepare/decodeへ累積させ、cache invalidateは共通business request factory内で行う。counter/prepare拒否より前にcacheだけを消す必要はない。snapshotはArcで共有しraw XMLをcloneしない。新規Arcのbounded control allocationも先課金するが、stable stdのArc::newでallocator全体のOOM abortをrecoverable AllocationFailedに変換できるとは保証しない
- 影響: DefinitionFailure/DefinitionOperationReply/DefinedOperationReply、接続内secret keyと最大16件/XML1MiB、Phase::Definitionとprobeの対応をT5の対象に含める。追加probe anchor探索を1加えてT5合計3/coding累計17。既存raw/command/program/service経路のbudget/取消回帰も同時に検証する。人物の承認が必要な製品方針変更は無い

## D25: CL返信待機に元の値所有を持ち越さない
- 背景: T5 R1の独立点検が、finish_definedのarguments scopeがCL返信awaitを囲み元値の秘密を不要に保持するmust1を検出した。rootはreport1を修正前に記録した。初回Linuxはpure164/client249成功後、client clippyのcollapsible_if2で停止した。最初の限定filterは0件選択だったため採用せず、test一覧を確認した正しいfilterでpeer9を実行した
- 決定: CL frameを準備した直後に元argumentsをdropし、以後の送信/返信待機へ持ち越さない。構築拒否時も同じ位置で破棄する。if-let chainで同じ条件を保ちclippyも修正する。peerがCL要求を読んで返信を保留中、futureをdropせず元Stringのdeallocation直前のゼロ化を観測する回帰を追加した
- 理由・代替案: 返信完了や取消後に消えたことだけを見るtestでは、長過ぎる保持を見逃す。独立testを旧sourceへ先に適用してbehavioral redを確認し、修正後greenにした。frame中の値は通常wire ownerが必要とするため、元値ownerと区別する。T5 R2は本修正/回帰のみを点検し0件
- 影響: 修正前のLinux結果とclippy失敗をinitial receiptへ残し、最終sourceで両OS行列を改めて実施する。root Current oracle1にerasure回帰1を加え、通常author14と合わせ新test16となる。追加anchor探索はなくcoding累計17を維持する

## D26: T5の接続consumerと保証範囲を検証結果へ固定する
- 背景: author通常14とroot Current oracle/返信保留erasure回帰の2を加え、基準6d929eeから新test16となった。rootが全OS/Cargo/原典/実機/変異を所有し、内部実装と独立点検のみを委譲した
- 決定: 最終Linux/Windowsはpure164/client250/同28 compiled Node無し250、両構成examples/clippy合格、Linuxfmt/pure check/workspace client check成功。18変異は全てexact1testのbehavioral failureで検出し全source復元、新16testを両OSで再成功、fmt再成功。T5 R1 must1を修正しR2は0件。strict/差分/秘密検査後にlocal commitしてT6へ進む
- 理由・代替案: queryとCLのtyped結果、raw keepers、cache provenance、最後のinternal requestのdelivery/dispositionを分ける。同一Budget/guard/期限・外部snapshot共有・送信前invalidate・未送信拒否・元入力消去を通常loopbackで反証した。Source Current-library観測はD23の安全な専有jobだけ、native取得/CL実機の合格へ転用しない
- 影響: verification/client-definition-t5.jsonへsource hashと失敗履歴・保証限界を固定。正式test/review、queue/PCML/新probe/親実機統合は未完了。pure依存境界を維持し、旧Node互換・移行・不正なfallback/自動再送を追加しない。codingの累計追加lookup17を維持する

## D27: Queueのlogical zeroを本文の欠落として捨てない
- 背景: rootが実ACS MessageQueue.receive/送信変換とErrorCodeParameter default、公式QMHRCVMの固定176・wait/key・optional CCSIDを開き直した。T6 authorはvariable returned領域がwire Outputのvirtual zeroへ掛かる場合、T4同様に拒否してよいかを確認した。XMLと任意binary領域は同じ意味ではない
- 決定: returned<=actual/requestedと全寸法を先に検査し、既存stored prefix/RLE展開へ収まればborrow、足りない場合だけreturned byte数を先課金し消去ownerへcopy/zero補完する。receiver全capacityを無条件materializeしない。QueueReplyがraw/optional returned image/rangesを所有し、空8/0では残余fieldを解釈しない。Outputのcopy_range_intoと既存copy_intoは同じcopy判断を共有する
- 理由・代替案: 正当なraw zeroを欠落エラーに変える案、未返却available分を補完する案、payloadをtrimする案は採らない。補完対象はすでにOutputが解釈したlogical returned内だけで、available不足はpartialとして残す。API error available!=0はmessageを解釈せず別結果、hostRC非0も別に保持する
- 影響: T6対象へOutput range copy核を補足し、virtual zero/returned imageの追加owner探索をT6で1、coding累計18とする。変換CCSIDは明示optionalの非負signed BINARY4域を扱い、0/65535を保持、他値のhost有効性とnative codec対応を混ぜない。rootがown QTEMPのzero payloadを追加測定し、wire上の省略を実測したという主張とは分けて記録する

## D28: 正当な末尾zeroのqueue本文を二経路で確定する
- 背景: D27のlogical zero/returned image境界を推測で決めず、rootは実ACS MessageQueue.sendInformational/receiveの変換経路を読み、専有jobのown QTEMP queueへ独自payloadを送った。事前の不在と作成成功を確認したqueueだけを削除する既存の安全手順を使った
- 決定: 末尾zero1/末尾zero2/全zero3の3caseを各2fresh JVMで測り、Source高位受信のtextとdirect QMHRCVMのdata bytesは完全一致、data長は2/3/3だった。Directは明示CCSID65535、固定format/selector/actionは37、errorは実ACS defaultと同じInput4zero/Output8で、全case returned error provided0/available0を確認した
- 理由・代替案: 原payload/key/jobはRAMだけで比較し、source-queue-zero-t6.jsonには閉じたkind/件数/booleanだけを残す。各caseRemove後empty、same job、own queue削除/不在、local closeが全成功。NULをtrim・欠落拒否・availableまでの成功補完へ変えない根拠とする
- 影響: これはAPIの正当なzero dataの実証で、実wireでzero省略が発生したかは未観測、native Rust queueの実行成功でもない。通常回帰はwire ownerが既に持つlogical zeroを独立literalで再現する。D27の追加lookup1に含め、coding累計18を維持する

## D29: Beginningのnative意味をNEXT/PRVへ限定する
- 背景: D4/F15のkey/wait制約だけではAny+Beginningが何を意味するか未具体化だった。rootがQMHRCVMのMessage key記述を確認し、hexzeroを初回位置として使う説明はNEXT/PRVに対して与えられていることを確かめた
- 決定: native BeginningはNEXT/PRVの初回位置としてだけ受理する。Any/First/Lastでは通信前拒否とし、opaque Bytes([0;4])はそのまま保持する。Bytes zeroをAbsentやBeginningへ正規化しない。Anyでzero wireが常にどう処理されるかを推測して断言する決定ではない
- 理由・代替案: selectorに無関係なzero keyという意味でBeginningを流用すると、型名とcallerの要求が食い違う。既知の語彙だけを閉じたnative契約にし、opaque keyの存在/有効性はhostが判定する。First/Last Absent、Next/Previous key必須、指定key時NoWait、Wait1..86400/-1の従来条件は不変
- 影響: T6の入力検査と独立literal token testに補足する。追加key意味の探索をT6で1加え、T6合計2/coding累計19。root oracleは固定tokenとjob encoding・共有range copy・returned限定imageを別構築で確認し、authorのwrong-family回帰と重複するtestは増やさない。出所: https://www.ibm.com/docs/ja/i/7.4.0?topic=ssw_ibm_i_74%2Fapis%2FQmhrcvm.html

## D30: T6の補強と検証履歴を最終sourceへ結ぶ
- 背景: author通常11とroot独立oracle3を追加。初回compileはZeroizing固定配列からslice readerへの型指定11箇所でE0308になり、rootが明示sliceへ修正した。未使用import1を撤去し、root oracleのDS11 inout期待値13を実ACS RCCallProgramRequestDataStreamのDS>=5ではusage3+30という事実/F4/N2に基づき33へ修正した。製品wireの挙動は変更していない
- 決定: Linux/Windowsはpure178/client264/同30 compiled Node無し264、必要examples/clippy合格、Linux fmt/pure check/workspace client check成功。初回First/Last opaque keyの変異は既存testのBeginning制約に隠れて生存し、opaque keyで単独検査するassertを追加した。part available・returned境界・偽emptyも他の不正と重ならない独立fixtureへ補強。最終21変異はexact1testのbehavioral failureで全検出・source全復元、14testと両feature clippy/Node無しを両OSで再成功。R1/R2独立点検は0件
- 理由・代替案: 最初から全検出したと記さず、初回mutation/compile/oracle失敗をqueue-t6.jsonへ分離する。全行列後の変更は既存2test内のassert/fixture補強だけで、製品sourceとtest関数数は不変なので、全264と補強後selected14の範囲を明記して採用する。Rust型上表せないnull/JS容れ物の入口は作らず、外部binaryは切断長/レコード形/相関family/declared・actual・returnedの形で検証する
- 影響: strict/差分/秘密検査後にT6をlocal commitしT7へ進む。root追加探索2にauthor報告のebcdic tables.rs候補参照1を加え、T6合計3/coding累計20。表の数値/式をコピーせず独立job1208/fixed37 literalを使う。native socket/queue作用の実機統合・T7/PCML/正式test/reviewは未完了

## D31: T7の単一要求consumerも共通の完了判断へ通す
- 背景: rootが現在のcall_service/finish_service/OperationGuard.executeとT6 plan/resultを読んだ。queueも同じterminal raw→typed decode→後置deadline→Ready時finishという判断を持つため、別のsocket/cache/完了判断を複製する必要はない
- 決定: receive_message(QueueName,ReceiveOptions)とQueueOperationReplyを追加し、同じBudget/guard/deadlineでprepare/execute/typed imageと最後の期限を検査する。単一要求の型付き最終化核をprivate genericへ共有し、service/queueのwrapperは型のpackingに留める。既存service APIと実decoder/lateCPU回帰を維持する。Definitionの複数要求scopeは変更しない
- 理由・代替案: 独自sendやqueue専用cache clearは共通判断を二重化する。共通factoryのinvalidateを使い、全actionを一要求で送り、retry/再接続/cleanup要求を作らない。Forever/Secondsはhostへそのまま送り、local timeoutを解除/延長しない。元key所有はprepare消費でawait前に破棄する
- 影響: client command owner/private child queue、明示client export、peer/private回帰とPhase::Queue/既存probeの閉じたphase名へ対象を補足する。Phase/probeのanchor追加をT7 lookup1、coding累計21として記録する。新たな原典/実機の未確定事項はなく、native queue実機統合は親へ残す

## D32: T7のOS行列と共有完了核の反証を記録する
- 背景: queue peer7/private2を追加し、既存service lateCPU回帰も同じfinish_typedを通す。author追加探索0、Phase/probeのroot補足1だけでcoding累計21を維持する
- 決定: Linux/Windowsはpure178/client273/同30 compiled Node無し273、必要examples/両feature clippy成功、Linuxfmt/pure/workspace check成功。独立taskcheck R1は0件。8変異はexact1testのbehavioral failureで全検出し、sourceを全復元した。期限変異は共通境界のpostcheckとguard最終checkの両方を迂回させ、queue/serviceそれぞれの実decoder closureによる遅延で反証した
- 理由・代替案: 同じ不変条件を支える二重の期限検査の片方だけを外して試験が成功しても、残る検査が働くため欠陥検出の証明にはしない。今回の変異はその境界全体を壊したときの検出であり、各個別行の独立必要性や網羅性を主張しない。通常行列とNode無し再実行・OS間の件数は重なる
- 影響: 復元後にqueue peer7/private2とservice lateCPU1の計10をLinux通常/Node無しで再成功し、fmt/client clippyを確認してからstrict/秘密検査/local commitへ進む。Windows行列は変異前の同一原文であり、復元一致を採用する。native queue実機、PCML、正式test/reviewは未完了

## D33: T8は既存の交差回帰と現行公開契約を同期する
- 背景: T5/T7のpeerは定義→CL→cache無効化、定義→queue→再取得、同じ累積Budgetとraw保持、取消/期限/秘密の交差を既に反証する。公開referenceにはconsumer未実装と返信別Budgetという旧記述が残る
- 決定: 二つのreferenceを実物API/制限へ同期し、verification/t8-boundaries.mdへ共通ownerと既存交差回帰を対応付ける。文書の実Rust断片は外部Cargo利用側で両OS型検査する。実装と同じ判断を写すだけの新testや検証専用の公開wrapperを増やさない。独立T8点検と全task完了後のcross点検を別に実施し、真の未検出境界が見つかれば必要な最小回帰を加える
- 理由・代替案: ~~T8で再度同じ全OS行列を回して件数を水増しせず、T7の同一製品sourceの検証を採用する。docs/対応表だけの変更は文書例compileと内部整合を検証する。~~ D34の消去寿命の実測により、製品修正と全OS再検証へ更新した。正式testの新workspace/examples buildとsmokeは別に実施する
- 影響: T8のrootは境界対応表/文書例/記録を所有、authorはreference2本だけを編集する。追加の原典/実機判断を推測で埋めず、PCML/新probe/安全native実機と上位/UI結線を未完了として維持する

## D34: cached CL実行の不要な元targetも応答待機前に解放する
- 背景: rootのT8交差点検で、missはtargetをprepare_sizeへmoveするが、hitはcache.findのborrow後に元targetが関数scopeへ残ることを発見した。authorも静的寿命を確認した。snapshot/入力値の消去ownerという同じ方針へ揃え、不要な元名前をreply待機用に持たせない
- 決定: held futureと返信保留peerで元ObjectName allocationの実解放前消去を観測する1回帰をrootが追加した。変更前はexact1testのassertion failure、hit側Ok(None)前のdrop(target)だけを加えて成功する。miss/key/snapshot/counter/送信処理は変更しない
- 理由・代替案: これはrawやcacheへ名前が不要という意味ではなく、元caller入力という追加ownerの寿命を短くする。snapshot/caller/OSのcopy全消去や情報漏洩が起きたという主張をしない。future自体をdropしてから消去を観測する弱い試験ではなく、CL応答前にfutureを保持したまま検査する
- 影響: D33の文書のみ想定をこの事実で更新する。T8対象へclient/command/definition.rsの早期dropを補足し、追加探索1/coding累計22。製品sourceを変えたためT7行列の採用で済ませずLinux/Windows全行列を再実行する。旧sourceでの行動失敗をverification/t8-target-lifetime.mdへ保存し、root発見を独立点検件数へ算入しない

## D35: T8の最終原文へ両OS行列と文書例を結ぶ
- 決定: Linux/Windowsはpure178/client274/同30 compiled Node無し274、両feature examples/clippy成功、Linuxfmt/pure/workspace check成功。実Rust2断片をmoduleへ包むだけの外部Cargo利用側で両OS offline checkとoffline locked check成功（実行はしない）。追加探索はD34の1、coding累計22。T8独立点検はR1指摘0
- 根拠: verification/contracts-t8.json、t8-target-lifetime.md。T8は新しい既存型の入口やNode依存を増やさず、原典/実機データを通常fixtureへ取り込まない。Source/liveの安全確認は親統合の代替にしない
- 影響: T1..T8全完了後のcross点検を1回実施してからcoding承認・strict・秘密検査・local commitへ進む。正式test/reviewとPCMLへ継続する

## D36: 正式testの表示環境準備を実行結果と分ける
- 背景: scratch helperはPATHのXvfb不在、展開済みXvfbのdisplayfd自動採番不成立でaidev smokeの前に失敗した。前子の確認済み専用display199/abstract Unix socket readinessへ戻した。共有socket dirの権限や他のserver、TCP設定を変更していない
- 決定: helperの実生出力をverification/formal-smoke-setup.mdとtest-resultへ保存し、実際に起動したaidev smokeの5scenario/SCS4case85step/7font候補の成功を別記する。95 tracked package入力のsnapshotでT8行列を採用した。製品修正や全274再実行とは記録しない
- 影響: 正式test R1は承認したが、後のreview R1 should1でtest/coding承認を取り消した。smoke成功の履歴は消さず、修正後sourceへR2検証を結び直す

## D37: 移譲されたDecimalも元Vecの保持capacityを予算へ入れる
- 背景: 正式review R1の独立内部点検が、Decimal::newがVec capacityを保持する一方、ClValue::decimalがlenだけを課金する不整合をshould1で報告した。rootもSecretBytes/Decimal/ClValueの実物を照合した。String/groupはcapacityを課金する
- 決定: SecretBytesとDecimalへcrate-private numeric getterを設け、ClValue::decimalが保持capacityを同じTotalBytesへ課金する。元bufferを複写/縮小して辻褄を合わせず、Decimalの公開値/桁数/scale/precisionを変えない。元capacityを一箇所のownerから参照して重複metadataを持たせない
- 理由・代替案: callerが既に確保したbufferでも、ClValueへ移譲して保持する時点でこのscopeの保持予算対象になる。桁数上限63と確保容量は異なる。len1/capacity大の数字Vecで上限直前拒否・exact容量成功・消費量を検査する。標準allocatorの実ページ/overheadまで測定したと主張しない
- 影響: T9として修正/独立点検/両OS/反証/strict/local commitを追加し、codingを再承認して正式test/review R2へ戻す。T9は既知対象で追加探索0、coding累計22を維持。R2はshould1解消とその差分に絞り、周辺旧欠陥へscopeを広げない

## D38: T9の容量反証と修正後の両OS検証を採用する
- 決定: 旧製品exact1testの行動失敗、修正後同じtest成功を1件の反証として保存し、Linux/Windowsはpure179/client275/同30 compiled Node無し275、両feature examples/clippy、Linuxfmt/pure/workspace checkが成功した。修正後libraryを参照する実Rust2断片の外部Cargo checkも両OS offline/locked成功。T9taskcheck R1は0件、追加探索0/coding累計22
- 根拠: verification/capacity-t9.json、t9-capacity-counterexample.md。R1should1の最小修正であり、桁数/scale/型/値やpublic APIの変更ではない。allocatorの実ページやoverheadの実測としない
- 影響: T9後のcross R2は保持容量と各constructorの同じ規則を確認する。coding再承認/local commit後、正式test R2/正式review R2へ戻す。正式review指摘の通算はshould1を維持し、解消後を0件に書き換えない
