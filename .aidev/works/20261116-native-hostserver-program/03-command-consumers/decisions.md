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
