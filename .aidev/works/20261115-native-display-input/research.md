# 調査: native欄入力とREAD応答（調査継続中）

## 調査の問い
- Q1: 標準入力dispatcher/移動/文字編集/AIDと未対応拡張の境界は何か
- Q2: 異常入力/locked/error-help/Reset/Helpの状態と返信/partial受理はどう変わるか
- Q3: 実READ種別/MDT/独立global状態/AID/SOH-PF/返却上限と応答のwire単位は何か
- Q4: SBCS/DBCS/Unicodeの編集単位/可変入力範囲と符号化をどう観測するか
- Q5: 現物のRust owner/予算/表示継続と既存静的検査の再利用接点はどこか
- Q6: 各READ画面/拡張属性/gridの実応答範囲と後続境界は何か
- Q7: insert/delete/erase/欄完了/mandatory/adjust/self-checkでどの状態を保持するか
- Q8: 既存native保存/clear/WCC/復元の新しい入力stateへの接点と寿命は何か
- Q9: 実機で安全に検証できる範囲と、未送信ローカル比較/実操作の区別は何か
- Q10: 作業の規模/結合/分割と次工程の実装アンカーをどう定めるか

## 判明した事実
一次jarは前workと同じSHA `0db33353452885e019718f5535fe58ba3030a1e3dc65755fd1ccedc56b3b07e6`。rootが原典を直読し、独占物の表現は持ち込まず事実と測定だけを記す。以下は設計ではなく変更前の観測である。

- F1: 未接続ECLSessionの実PS classはPSNVT5250、初期NVTmode=true。PSNVT5250.keyDownはNVT中はaDS.sendへ渡し、そうでないとPS5250.keyDownへ委ねる。prototypeのcursor/入力不一致はこの経路差であり5250目標に使えない。public ECLPS.setNVTmode(false)の明示後に実値falseを検査して合成観測した。根拠: jarのPSNVT5250.keyDownをrootが今回CFRで直読、ECLPS bytecode setNVTmode/isNVTmode。デコンパイル物はscratchのみ
- F2: PS5250.keyDownはlocked時に特定の非文字キーだけ通し、error_help_mode中も通常入力とは別経路になる。返り値trueは文字受理を保証しない。根拠: PS5250.java keyDown:246–539、F3のnumeric/cursor/flagsと返信の実観測
- F3: 合成6case×dispatcher/direct helperの2経路×2独立JVMを確認（`acs-input-entry-observations.json`）。通常Aはcursor2→3/masterMDT=true。numeric-onlyへのAはcursor維持・GDS flag1=1/flag2=0/body[0,9]を送出してerror_help_mode=true。欄外Aは同形body[0,5]。dispatcherはこの拒否でもtrue、直接processCharKeyStrokeはfalse。locked Aはdispatcher false/不変、直接helperは外側gateを通らず変更するため両者を同じ契約として使わない。単一欄Tabはcursor2、A入力後Enterはcursor3/locked=true・input応答を送出する。すべて未接続・合成入力で実機送信ではない
- F4: PS5250.setErrorCodeはerror値/モードを設定してprocessAIDを経由し、processAIDCodeがエラー時Helpを特別なAIDへ変える。単なるthrow+rollbackではない。根拠: PS5250.java setErrorCode:631/processAIDCode:564、DS5250.sendAid:2580、F3の副作用。errorの処理順とReset/Helpの追加測定は継続中
- F5: DS5250.sendAllのall-field側はkind0x06/0x42/0x72、masterMDTがtrueのときだけFFT列挙を開始する。modified側は0x07/0x09/0x52/0x82/0x83、欄ごとのMDTを列挙しSBAを挿入する。Null/末尾Null/符号付き/Unicodeと即時latchの分岐が異なる。根拠: DS5250.java sendAll:2372–2578（直読済み）。詳細はF14/F19/F22/F29で数値確認した
- F6: DS5250.sendAidはpending_read=0の一部AIDをpending_aidとして保持し、Help/Sysreq/Attention等を別header経路に分け、SOH-PF/一部AIDはpendingREAD時にcursor/AIDだけ送る。通常入力応答後にpending_read/readPendingを解除する。根拠: DS5250.java sendAid:2580–2738。hiaid/lockedと個別経路の数値測定は継続中
- F7: source masterMDTは独立したPS状態。setMDTがtrueにし、SFはstart0特例を除くmodified欄でtrueにする。resetMDTFieldsは空table時に触らず、非空時は一度falseにして残るmodified欄でtrueへ戻す。restoreFFTはmodified欄でtrueを設定するが、その関数自体に無条件false代入は無い。根拠: PS5250.java setMDT:3494/addFieldToFFT:3544/resetMDTFields:2460、FFT5250.java setRestoredFFT:364。寿命をFFW集合から毎回推測しない。別経路/境界matrixはF27を参照
- F8: Field5250.getFieldContentsは宣言長のHostPlane、getFieldContentsByUnicodeは返却長/2等の条件に従ってTextPlaneからunitを列挙し、FFFFを飛ばしwide単位で物理位置を進める。根拠: Field5250.java:309–347。DSはさらにsigned/末尾Null/TD等を適用するため一般Codec.encodeだけを返信規則と見なせない
- F9: READ画面はPS.getBufferのHostPlaneを用い、simple/printで上位byteの扱いが異なる。extendedでは行末Null/NLSを取り除き、NLS命令と行終端FFを含む。根拠: PS5250.getBuffer:3530、DS5250.processReadScreen:2858/processReadScreenEA:2893–2953。grid派生のneutral plane境界はF19/F32で確認した。nonzero gridは今回未確認
- F10: MandatoryFillはmodifiedかどうか/現在位置/欄の全Null・全非Nullとsigned末尾除外を扱う。modulusはHostPlane低nibble等の既存static規則がある。根拠: Field5250.checkMandatoryFillField:636/isAllNulls/isFieldFull:648–670/checkModulusField:720–779、PS5250.processAIDCode:564。前workのstatic validationと状態検査の接点は内部索引待ち

- F11: 現nativeのReadRequestはkindのみで最終Screenを後処理しても命令時点の状態を再現できない場合がある。原典もGDS0x06/0x07でsendAllしてからprocessCommand、command0x72/0x83もその地点で送る。根拠: internal-anchors §4、DS5250.tokenizeData:1004–1016/processCommand:1281–1292。返信時点matrixを追加してから責務を決める
- F12: 未秘匿Frameから返却するBytesと公開Screenからのmasked表示は別の所有境界。既存Codec EncodedはDebugでbyteを示すため、新しい入力/返信の診断へ直接deriveしない。根拠: internal-anchors §2/4/5、crates/ebcdic/src/codec.rs::Encoded、tn5250/model.rs::Bytes。具体的な試行/返却APIは未決定
- F13: source reset/clear/restoreのmasterMDTとfieldExitReqFlagは自動に同じ寿命にはならない。SF modifiedの通常startでmaster true、さらにderived requires-exit（explicit/signed/right-adjust）がある場合だけruntime exit required flag true、start0 branchではその設定を通らない。restoreFFTもstart0を別扱いにする。根拠: PS5250.addFieldToFFT:3544–3578、FFT5250.setRestoredFFT:364–388。保存/clear/WCC/空field matrixを追加測定する

- F14: READ ordinary/embedded+trailingNull、signed negative、Unicodeの3variant×8kind×直接sendAll/実dispatcherの2経路＝48行を2独立JVMで確認。24組すべてbody一致。all0x06/0x42/0x72は全欄を連結、ordinary Null→0x40、Unicode Null→U+0020。modified0x07/0x09/0x52/0x82/0x83はSBA＋末尾Null除去。0x09/0x52だけ内部Null→space、signed末尾sign除去とdigit低nibble負overpunch。0x07/0x82/0x83は内部Null/signを保持。modified UnicodeはTD16＋BE16 byte長＋u16BE、all UnicodeにはTD無し。0x72/0x83実commandとGDS0x06/0x07のAIDは0。根拠: `acs-read-reply-observations.json` とF5/F6一次関数。対象外variant/DBCS/最大長/empty/master偽は追加調査する
- F15: 14合成操作列・65stepsを2JVMで一致確認（`acs-input-sequence-observations.json`）。numeric error後の通常文字はhelp gateで抑制、Reset後は再入力可。locked中のResetはerrormode無しでは通らず、Insert toggle等の許可キーは別。mandatory-fillのTabはerror20、mandatory-entry未変更欄＋別欄変更後Enterはerror7、explicit exit欄満杯後追加はerror24、right-adjust未完了Enterはerror32。明示欄完了でright-zeroは[0xF0,0xF0,0xF1,0xF2]、right-blankは[0x40,0x40,0xC1,0xC2]、signed-minusは[0x40,0xF1,0xF2,0x60]。monocaseはa/b→[0xC1,0xC2]、通常欄は[0x81,0x82]。すべてunconnectedのsource操作で、実ホスト受理/実UIの合格ではない。入力/操作の細部をこの14列だけで全面同等とはしない

- F16: 4CCSID（37/273/939/1399）×6mode（none/Only/Pure/Either/Open/Unicode）×6scalar（A/一/全角space/U+2000B/Euro/U+1F600）×dispatcher/直接helper＝288行を2JVMで再現し、144組のhost/text/DBCS/Unicode/cursor/MDT/help/欄と送信が一致した（dispatcher専有keyProcessedを除外し110組で相違）（`acs-character-input-observations.json`）。37/273のnon-Unicodeモードへ補助文字を入れる40行ではsourceがArrayIndexOutOfBoundsException、これは成功目標ではない。最初の検査scriptで「全例外無し」の仮定が失敗したが、観測データ自体は二回一致し、例外を含む目標として分離した
- F17: F16のUnicode欄へU+2000B入力は全4CCSIDでcursor2→4、Text[55360,56331]、Unicode roles[145,146]、つまり**入力では補助scalarを2物理桁**へ置く。受信WDSFの2UTF16 unit→4物理桁とは同一ではない。続くREAD0x42のUnicode返信は先頭unit216,64だけになりlow surrogateを落とす。U+1F600もhigh216,61だけで同じ。2経路/2JVMで一致した原典の情報破棄であり、nativeは同じ破棄を義務としない。根拠: `acs-character-input-observations.json` mode5/scalar131083,128512、PS5250.putSBChar:3334–3437/putDBChar:3439、Field5250.getFieldContentsByUnicode:309。DBCSから復号したfull scalar Two/受信wire unit Fourと既存型の区別を崩さない。nativeの具体的返却長/範囲は追加測定後にdesignで決める

- F18: 匿名実機を2接続し、実際のACSがNVTmode=false/24×80/FFT2であることを確認した（`live-local-input-observations.json`）。入力前にproxyの送信gateをlock下で閉じ、JavaへGOを返してからローカルcanary X/Enterを操作した。pre-gate送信は122byte、post-gateクライアント応答19byteは各回1recordを遮断し、全upstream送信callのmeterでgate後転送0を確認した。各incoming GDS73byte startup/883byte表示を別の**未接続**ACSへRAM再生し同じローカル操作をすると、実接続ACSの遮断した返信と完全一致した。client入力を実ホストへ転送せず、server資産/資格情報/画面/返信/hashを保存しない。Rust入力実装はまだ無いためnative比較は未実施。ホスト側の応答受理やサインオンを確認したとはしない。TCPの送信call数5/6は分割条件で変わり、同じbyte量を別のprotocol件数に読み替えない。F1のcanonical未接続5250経路が、この実画面/局所操作でも妥当な比較経路になることを確認した

- F19: 6画面READ（0x62/64/66/68/6A/6C）×normal/実alternate geometry×ordinary/NLS+literalFF×直接formatter/dispatcher＝48行を2JVMで一致確認（`acs-read-screen-observations.json`）。grid planeは明示したneutral zero条件であり、非zero grid所有を検証したとはしない。Source captureはprotected send境界で、EA等のrow FF二重化を含む一方sendDataのLL下位FF処理は手前。例: normal ordinaryの0x64はcapture63byte/論理LL37、0x6Cはcapture268/LL242。24行分FF重複と末尾IAC EORをlogical GDS byte数へ混ぜない。raw FF/NLSを含む画像byteの最終transport確認は未完了。根拠: DS5250.processReadScreen/EA:2858–2953、getHorizontalGridInfo/getVerticalGridInfo:3534–3582、grid formatter:3583–3711/3746–3915、sendData/sendDataWithCareFF:3158–3196
- F20: 基本288に追加し、5CCSID（930を含む）×6mode×16scalar（kana/case/control等）×2entry＝960行を2JVMで再現、480組のhost/text/DBCS/Unicode/cursor/MDT/error-help/欄/送信が一致（dispatcher専有のkeyProcessedは比較対象外、408組で相違）し例外0（`acs-character-extra-observations.json`）。通常930欄へのaはText97/host0x62で小文字のまま、37/273/939/1399もText97（host0x81）。CodePage.toUpperの`icodepage==290`という分岐だけから、930も大文字強制だと推論しない。根拠: CodePage.java toUpper:2548/isValidChar:2606、実測a/fieldNone。現5CCSIDのdefault valid判定は原典の限定290/Yasuda等の条件と区別する
- F21: monocase FFW0x4020の5CCSID×ordinary/Unicode欄×8scalar×2entry＝160行を2JVMで一致確認（`acs-monocase-observations.json`、entry間の比較ではkeyProcessedを除外し60組で相違）。Unicode欄のéはU+00C9、ßはU+00DFのままでSSへ展開しない。dotless iはI、long sはS。wide fullwidth lowercaseはwide判定によりcase変換せず、補助scalarも2桁入力を維持する。37/273のnon-Unicode Deseretにsource例外4行があり、成功へ含めない。原典Character.toUpperCase(char)の全65536unitを2JVMで列挙し非identity1190pairを取得（`acs-unit-upper-observations.json`、Java21.0.13.0.3）。これは一般String casefoldとは別であり、使う条件はPS5250.inputChar/insertCharの原典分岐に従う
- F22: 13の時点/latch/header列を2JVMで再現（`acs-read-timing-observations.json`）。GDS0x06/0x07とinline0x72は返信後にWTDでA→Cへ変えても返信はA。画面0x62→WTD→0x62は2時点の応答となる。inline0x72二回はlatchにより1応答、0x83二回は2応答。GDS0x06二回は2応答/read_imm6、0x07二回は2応答/read_imm0。GDS13/14/15/16/17もREAD commandを受理しheader opcodeを保持する。現native applyは13..17を未対応にしているため、対応READを追加する際にこの入口の対象範囲も確定する。根拠: DS5250.tokenizeData:992–1016/processCommand:1281/1387、内部anchor §4
- F23: 基本F16のordinary non-Unicode 37/273欄に一を入力すると、TextはU+4E00のまま/Hostは0x6F、READ0x42は0x6Fを返す。入力の見かけ上の受理とwire表現不能を混同しない。CodePage.IsDBCSCharにはUnicode field/CCSID/FontMetricsで異なる入口があり、unicode_widthのcanonical unit幅を非Unicode入力へ一律流用できない。根拠: CodePage.java IsDBCSChar overloads:1169–1233、PS5250.inputChar/putSBChar、`acs-character-input-observations.json`。sourceの情報破棄をnativeでどう扱うかはdesignで明示し、既存static check_character_rulesの厳格なEncoding拒否をsourceの実編集と同じAPIと断定しない
- F24: Source pending_aidはREAD無しの通常AIDで保持し、processCommand footerのcheckPendingAidがpending_readと両方非0ならsendAid→pending_aid0→lastReadCC2 preprocessを行う。原典のcurrentSBAとcursorは引数/取得経路で区別する。根拠: DS5250.sendAid:2594/checkPendingAid:3107/processCommand footer:1387。Sysreqはmessage rowの一時欄だがSave5250のtype3が全frame/FFT/cursor/insert/lockを退避し、message ack type2のsubsetとは異なる。UnicodePlaneはこのsource Save5250の退避に含まれない（全画面型でも同様）。根拠: PS5250.processSysreq:3890/saveMsgLinePosition:3653/saveScreenInfo:3676/restoreScreenInfo:3714、Save5250 constructors/restore。AID/保存/clearの数値matrixと個別情報保持例外は追加調査中

- F25: Enter/F1/F24/Clear/Help/Print/Home/PA1–3/Attention/TestRequestの12AID×pending0/0x42/0x52/0x82×keyDown/processAIDCode＝96行を2JVMで一致確認（`acs-aid-input-observations.json`）。READ無しでは通常10AIDを予約してkeyboard lock、後続READで1応答する。Attentionは即時flag1=0x40/lock維持、TestRequestは即時flag1=0x02/lockとなりpending予約しない。通常AIDの符号byteへすべて押し込まない。rootがSave5250Net.saveInformation:85/restore:176を再読し、既存native Controls.aid（saved::Selected.aid）が保存している対象はsource pending_aidであることを確認した。private名の整理は設計で扱い、同義の余分な2変数を作らない
- F26: SysReq→X→Enterの3CCSID×BMP/補助glyph×dispatcher/直接helper＝12行を2JVMで一致確認（`acs-sysreq-observations.json`）。sourceは全frame/FFT/cursor/insert/lockを退避してmessage rowを一時欄にし、Enterはflag1=4/opcode0/body[0xE7]、元frame/FFTへ戻る。masterMDTはfalse→trueのまま残り、FFW集合から無条件導出できない。既存glyphのHost/Textは戻るがUnicode roleは全3CCSIDで失い、37ではDBCS roleも戻らない。SysReq全画面退避でもD30のmessage部分退避と同系統の情報破棄が再現し、nativeの完全PhysicalCell保持が必要になる。actual hostへのSysReq送信やUIの合格ではない
- F27: masterMDT/fieldExitReqFlagと保存の7状態×2save入口selectorを2JVMで確認（`acs-master-snapshot-observations.json`）。normal modified SFはmaster true、start0 modified SFはfalse。normal exact SFでFFWをunmodifiedにしてもmaster trueが残る。ネット保存はruntime fieldExitReqFlagを保ち、FFW metadataだけでは足りない。full save→CU→restoreでstart0の入力済みfieldは値/modified/exitflagが戻ってもmaster falseになり、READ-allがデータを返さない。saved masterは無条件の復元subsetではない。反対にpartial save後、範囲外の第2欄にX入力→partial restoreではX/current master trueは残り、global FFWはsnapshotのunmodifiedへ戻る。nativeでsaved masterを無条件上書きすると範囲外入力を落とすため、情報保持とsubsetの双方をdesignで明示する。full saveのgeneric/direct入口が異なるのはcases3..5で、他は制御の反復。初版case6は新欄作成後の施錠で入力が通っていなかったfixture誤りを発見し、unlockと実際のHost82/master検査を追加して2JVM取り直した。古いcase6をSourceの復元効果とはしない

- F28: CodePageのlegacy/Unicode判定を5CCSID×2mode×65536 UTF16unitについてpublic overload（FontMetrics=null/直接CCSID）双方で照合し、2独立JVMで全件一致した（`acs-unit-width-observations.json`）。non-Unicode wide数は37/273=0、930/939=56009、1399=56010、Unicodeは全5種54089。inclusive intervalはnon-Unicode24本（37/273は0本）、Unicode118本。Unicode fieldのcanonical幅とnon-Unicode幅は別の実測値で、FontMetrics/accents未指定という条件を保持する。根拠: CodePage.IsDBCSChar:1169–1233
- F29: session37/939×fieldCCSID37/1200/13488×9返却上限×sendAll直接/実READ0x72＝108行を2JVMで再現し54組の返信/例外が一致した（`acs-return-length-observations.json`）。宣言6桁のASCII ABCDEFは既定で3 UTF16unitを返す。max1は0unit、max3は1unit、max12は宣言全6unit、max20は欄外のZも含め10unitを返した。FCWがnonzeroであることがUnicode判定で、fieldCCSID37も本fixtureではUTF16BE返信になった。max32768はsigned short長が負となり12行NegativeArraySizeException、65535は-1/2の切捨てで空返信。source例外はnative成功目標へ含めない。欄外Zを返す正常ケースはF37/D15に従い受け入れる（当初の宣言範囲限定案は撤回）。input endは返却上限によらず4。根拠: Field5250.getLength:293/getFieldContentsByUnicode:308/getUnicodeEndPos:1174、DS5250.sendAll:2372。返却上限を宣言長の単純capと誤読せず、安全な走査対象の設計が必要
- F30: DBCS939/1399×Only/Pure/Either/Open/Unicode×BMP/補助scalar×7編集操作＝140行を2独立JVMで再現（`acs-edit-span-observations.json`、dispatcher経路のみ）。例外0。source Unicode欄ではDelete/BackspaceでTextを2桁詰めてもUnicode rolesが旧位置に残り、InsertでもrolesがTextに追従しないケースがある。補助scalarの第2物理桁からEraseEOFは先頭high surrogateを残す。rootはPS5250.inputChar:2702–3084/insertChar:3093–3236/processDeleteChar:4223–4364/eraseToEOF:4398–4472を直読し、移動/消去するplaneの差を確認した。nativeは全PhysicalCellとspan閉包で整合を維持し、この情報欠落/不正surrogate状態を再現する必要はない。sourceとnativeの例外を明示して試験目標を分ける
- F31: Either欄にAまたは一を入れ、exact SFでnumeric-onlyへ変えてから逆型の文字を入力する3CCSID×2方向×2entry＝12行を2JVMで再現（`acs-either-reject-observations.json`）。error9の拒否でも既存A/一が消え、Either型が切替わり、wide→narrowではcursor3→2になる。rootがcheckDBCSField:3236/checkSBCSField:3282/inputChar:2702の実行順を直読し、型変換/消去/MDTが文字検査より先であることを確認した。sourceの拒否副作用は画面情報を捨てる実測例であり、nativeで拒否前の値を維持する場合は明示的な例外判断として扱う。error-help通知等の正規拒否効果と、一切の値変更をrollbackすることを混同しない

- F32: F19と同じ48画面READを、capture overrideで止めず原典のsendData/sendDataWithCareFF→TransportListenerまで通し2独立JVMで一致した（`acs-transport-read-observations.json`）。12組のneutral ordinaryはlogical LL/row escapeが整合する。raw literalFFを置いた12組は、24/27row終端FFは二重化されるがpayloadのliteralFFが1箇所二重化されずtransportへ出る。一般IAC escapeを担うnative wire ownerを一度だけ使う設計が必要で、caller側で行終端だけを二重化したbytesをlogical replyへ入れない。rootがDS5250.processReadScreen/EA:2858–2953/sendData:3158–3196を直読してこの差を確認した。transport listenerは実socketの手前であり、実ホスト受理を確認したとはしない。初版probeはStopCommunicationのcleanup eventをsend eventと誤認して終了失敗したため、計測後にlistenerを外して2JVM取り直した
- F33: 内部独立点検で、F13のexit flag条件とdispatcher専有keyProcessedの比較除外が説明不足と判明した。原典SF:3544–3585を再読し、exit flagはmodifiedに加えてfieldExitRequiredを要する条件へ訂正した。entry系artifactへ比較範囲/keyProcessed差110/408/60組を追記し、READ timing/master snapshotへcase別入力操作、AIDへsource key名を補足した。過去の包括的な「state一致」をkeyProcessedまで同一という意味では使わない

- F34: rootがPS5250.moveCursorWithMandFillCheck:1630/performRightAdjustFill:1658/performMandatoryEnterFieldCheck:2551/reserveRoomForInsert:4838とField5250.checkMandatoryFillField:636/checkModulusField:720を直読した。欄離脱時はmandatory-fill→modulusの順で、失敗は元欄startへcursorを戻す。insert roomは末尾Null/space/全角spaceを数え、SOSIは空きに数えず、Unicode length enforcedではwide2桁に末尾空き1桁でも1桁伸ばす場合がある。right-adjustはsignedのsignを除外、Only/Either-activeのSOSIを除外し、末尾Null数だけ右へ移して埋める。移動するplaneにはUnicodeが含まれずF30同種の情報整合例外に注意する。これらの事実は一般テキストエディタの仕様で代替しない
- F35: rootがFFT5250.firstInputField/nextInputField:229–275/firstModifiedField/nextModifiedField:277–337/checkMandatoryFieldCheck:339–362を直読した。READ列挙とカーソルのnonbypass列挙は別で、READはbypassを一律skipしない。resequence無しはFFTの先頭要素からstrict-greater探索（F40）、継続の第2以降はnextでskip。resequence有りはfirstResequence/nextResequenceの経路を使うがcurrent nativeが受理するdeclarationの範囲と分ける。global mandatory-entryはbypassを除く未modified必須欄がありmasterMDT=trueのときだけ先頭違反startを返す。source start0は戻り値0という「違反無し」sentinelに衝突するため、この境界のnative目標は明示的に検査する必要がある

- F36（T1追加確認）: 欄完了待ちstateをpublic setterと実4文字入力の別経路で成立させ、WCC1の8group/CU/ClearFMT計20行を2JVMで測定（`acs-runtime-lifetime-observations.json`）。10組のmaster/field_exited/error-help/pendingAid/field数が一致し、全20行でfield_exited=trueを維持した。masterはgroup0/1/4でtrue、2/3/5/6/7とCU/CFでfalse。これはfield_exitedのack/CU/init時点での保持判断（D13）を補強する。message ack自体の実操作はこのmatrixに含まず、原典restoreScreenInfo/clearErrorModeの直読で保持subsetを確認している

- F37（T2追加確認）: Unicode指定FCW90/91無しで、5CCSID×9maxReturn×sendAll直接/READ72＝90行を2JVMで測定（`acs-plain-return-length-observations.json`）。同一CCSIDの18行はすべて同じ6byte ABCDEF返信で、max1/3/32768/65535でも例外無し。原典Field5250.getFieldContents:332–347の宣言length読取、getFieldContentsByUnicode:308–329のgetLength読取という別経路を再確認した。maxReturnを全欄のREAD byte capとするD7の未測定な一般化を撤回する。Unicode F29はmax20で欄外Zも実際に返すため、宣言範囲限定というD7判断もACS正常目標に反していた。private wire返信の走査は要求unit数を実physical所有境界内で有界に実行し、公開Screenの秘匿とは混同しない。Scalar片割れ/sourceのsigned負長等の情報破棄/例外は引き続き別のnative境界として扱う（D15）

- F38（T2追加確認）: SFの10FFW×start0/2×GDS/PS.addField入口＝40行を2JVMで確認（`acs-exit-ready-observations.json`）、20組の安全stateが一致。原典Field5250.isFieldExitRequiredField:531はexplicit bit、isFieldExitRequired:539はexplicit OR signed OR right-blank OR right-zero。source SFが呼ぶのは後者で、nonzero start/modifiedのsigned/right-adjustもruntime flag=trueになる。F14 signed variantのbefore.fields既観測もtrueだった。T1でnative field_exit_requiredだけを使ったroot判断は狭すぎ、T2でrequires_exitへ訂正する（D16）。通常4800はfalseというF33の訂正は維持し、全modifiedでtrueという古い解釈にも戻さない
- F39（T2追加確認）: signed10variant×8READ×直接/実command+Aid＝160行を2JVMで確認（`acs-signed-read-observations.json`）、80組のbody/例外が一致。0x60 signだけ前byteを低nibble/D-zoneへ変え、非digitの0xFFも0xDFになる。modified09/52は末尾Nullを先にtrimし、trim後長が宣言と同じ時だけsignを除去する。retained signed長1はpositive/Null/blankならall返信0byte、modifiedはSBAのみまたはsign維持。negative1byteは5変換family×2route＝10行ArrayIndexOutOfBoundsException、他150行正常。nativeのnegative1byteは固定ReplyCapacityで保持し例外を成功へ数えない。根拠: DS.sendAll:2372–2578直読と本fixture。1桁欄はvalid普通欄からexact SFでsignedへ再利用して成立させた
- F40（T2追加確認）: 4欄の通常/逆順/先頭swap/逆順先頭だけunmodified×8READ×2entry＝64行を2JVMで確認（`acs-read-order-observations.json`）。32組のbody一致。bypass modified欄Aも含む通常ABCDは全て出る。逆順DCBAではDのみ、swap BACDではBCDのみ。逆順先頭Dだけunmodifiedならmodified返信はprefixだけ（CBAがmodifiedでも拾わない）。tableはpublic Vectorで合成並替した保持状態で、通常SF生成手順と混同しない。rootがFFT.addFieldToFFT:60–85/firstInputField:229/nextInputField:243/firstModifiedField:277/nextModifiedField:296を直読し、先頭要素から始め、以後table先頭から現startより大きい最初の適格欄を探すことを確認した。(start,id)sortでも全Vec列挙でもない。header opcode差を除くbody比較でありfull packet一致とはしない

## 影響範囲
現物nativeのdatastream private Frame/controls/欄、Screen参照/静的検査、wireのGDS/AID/BytesとEBCDIC owner、予算/継続/保存に跨ぐ。新UI/HTTP/Session/socketは今回完成させない。内部のfile:lineは `internal-anchors.md` に記録した。

## 実現性 / リスク
入力の返り値だけで受理/拒否を判定しない。NVT初期経路を5250と取り違えず、合成のdispatcherと直接helperの異なるgateを区別する。独立global/欄単位stateを追加する場合、clear/WCC/保存/復元/継続/retained費用を同時に確認する。原典の固定配列長/例外は実測して扱いを決める。F1–F35とQ別到達点で、今回標準入力を設計する材料と未確認境界を分けた。対象の確定は次のdesignで行う。

## 実装アンカー
変更前のnative索引は `internal-anchors.md` に内部read-only調査として記録済み。一次の探索起点はPS5250.keyDown/processCharKeyStroke/inputChar/insertChar/processDeleteChar/processFieldPlusMinusAndExit/processAIDCode、DS5250.sendAll/sendAid/processReadScreen/processReadScreenEA、Field5250の取得/検査、FFT5250の列挙/必須欄検査。デコンパイル物はrepo外scratchで読み直し、vendorコードやコメントをrepoへ写さない。

## 実装時の注意
秘密を含む本来のwire返信と、秘匿済み公開Screen/診断を分ける。実機payloadや資格情報を通常fixtureへ使わず、合成numericを使う。rootのみ一次/実機/外部を触る。未対応のキー/拡張を空効果の成功stubへ変えない。依存workは完了済みだが入力/READの新APIはまだ存在しない。

## design への申し送り
F3だけで全入力の拒否/atomic性を決めない。F1–F35の観測と以下のQ別到達点を入力にdesign/architectureで対象・状態・実装分割を確定する。



## Q別の到達点と残る境界
| 問い | 回答の根拠 / 設計で決めること |
|---|---|
| Q1/Q2 | F1–4/15/24–26/31/34、標準dispatcher/lock/error-help/論理キー。文字拒否でも通知やcursor変更を伴う。Bidi/hex/paste/wordwrap/continued/ENPTUIやGUI keybindingは今回完成の対象へ黙って含めない |
| Q3 | F5–8/11/14/22/25/27/29/35、READ-all/modified/即時、MDT独立、pending Aid、Unicode返却、header。maxReturnによる欄外走査とsourceの半scalar破棄を採用しないための安全契約をdesignで明記 |
| Q4 | F16/17/20/21/23/28/30、canonical Unicodeとlegacy幅、入力Scalar Two/受信WireUnits Four、CCSID別fallback。変換不能plain入力のsource置換は情報損失なので別目標へ分ける |
| Q5 | `internal-anchors.md` §1–7。public Screenを返信元にせずprivate Frameで所有。複数replyの時点/費用は同一Ledger。新APIの確定と継続への結線はdesign責務 |
| Q6 | F9/19/32、6screen READのneutral grid/sizes/NLS/FF。nativeにnonzero grid ownerが無い点と、source transportのliteralFF未escapeを明示。実ホストへこれらの合成READ replyを送って受理させる検証は未実施 |
| Q7 | F10/15/30/31/34/35。standard edit/adjust/checksum/mandatoryを扱い、原典の破壊的拒否・Unicode role残骸と健全なspanを区別。未測定の全拡張を成功stubにしない |
| Q8 | F7/13/24–27、internal §9。master/fieldExited/runtimeexit/errorHelp/Sysreq/既存pendingAidの別寿命、snapshot partialと範囲外現在値を明示。native保存の新runtime形式は新規current-onlyで設計し旧readerを足さない |
| Q9 | F18/live metadata。実ACSの局所編集と同incomingの未接続ACS返信一致を2接続で検証した。gate後転送0。native未実装、ホスト受理/サインオン/新UI/実IMEは未確認、後続境界 |
| Q10 | 入力状態/編集/READ/保存/予算/継続に結合する。architectureを挟み、rootが計測済み数値目標をtask単位へ切り、独立内部点検＋local commitを各task後に置く |

本researchはsourceと現物の事実を集める工程であり、実装済み/ACS全面同等とするものではない。最終対象・明示Unsupportedと後続・原典情報破棄の例外はdesign/architectureへ記録する。ユーザー追加判断を要する選択は現在無い。
