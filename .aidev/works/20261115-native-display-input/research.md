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

- F41（T3追加確認）: six screen READ×2geometry×6variant×formatter/command entry×TransportListener/実TransportのRAM OutputStream＝288行を2JVMで一致確認（`acs-screen-deep-observations.json`）。全例外0、listener/実send→writeOutputStreamの144組がpacket一致。実objectのsend(byte[],int)/writeOutputStream ownerはともにTransport、rootはDS.initializeTelnet/NVT5250→NVT→Telnet→Transportの実method ownerとTransport.send:305–364/writeOutputStream:1356を直読した。Transportは渡されたbyteをoutputstreamへそのまま書く。threadManagerは測定のwrite後scheduleだけをno-op proxyにし、socket/StartCommunicationを使わない。F32のliteralFF未escapeは下流が補うという推測を採用しない。実socket/host受理は未確認
- F42（T3追加確認）: neutral grid6Aは先頭5zero＋各row1..rowsの5byte header（data長cols/grid長0）と全cols Host。6Cは先頭5zero、非最終rowはHostだけで末尾trimしNLS Beginをbyte前/Endをbyte後、rowFF。header長は全rowのNLS数*3＋Hosttrim長＋1。最終rowはheaderにtrim長を使いながら全colsをemitし、全NLSをbyte前へ置く。正常captureのLL242/3714やlast rowの差をこの手順で説明できる。rootはDS.processReadScreenToPrintWithGridline:3583–3711/getRowIGCEACount/getRowTextLength:3723–3744/同EA:3746–3915を直読。Callerが挿入したLL低FF/rowFF/grid header FFの二重化は、測定Host/NLSから既知の境界だけで除きpayload byte自体はコピーするnormalizerでlogical GDSを得た。generic Telnet decodeや全FF一律collapseではない
- F43（T3追加確認）: 6Cの非最終rowでHost末尾Null上にNLS Begin/Endを置くと、planeには4markerがあるのにpayloadはHosttrim内の2markerだけになった（variant5×2geometry×2entry×2transport＝8行）。6C Source logical LL250/320に対し、Nativeは失われた2markerとNull spanを保持し263/333になる目標を分けた（追加13byte）。同markerを最終rowへ置くvariant4は全cols emitのため4markerとも残る。64/68もNLSを含むtrimなので4markerを保つ。288中280行はSourceのlogical本文へ合わせ、8行だけ実測された情報破棄の例外とする。FF/header長255/511の新variantも検証し、128/129markerのbyte前後を混同しない

- F44（T3追加確認）: queued Enter/ClearとPF境界8key×4mask×READ42/52/82×keyDown/processAIDCode＝240行を2JVMで一致確認（`acs-queued-aid-observations.json`）。120組の返信/pending/read/cursor/lock一致。queue時cursor3/locked true/pendingAid保持、READ footerの返信cursorは1-based[1,4]、その後cc2=8 preprocessでICのcursor2へ移りunlock、pending/readは0。PFはF1–8がByte7低bit→高bit、F9–16がByte6低→高（F13–16はAID B1–B4）、F17–24がByte5低→高。masked Fnはcursor/AIDだけ、mask無し/別bitなら欄内容付き。Enterは全maskでも欄付き、Clearは常にprefixだけ。rootはDS.isSOH_PF:2999–3100/checkPendingAid:3107–3114/processCommand footer:1387を直読済み。byteが0/34個の直接AIDの型語彙である現在native保存は、header-only/未知pending byteを固定不正payloadとして拒否する（D19）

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

- F45: rootがDS5250.tokenizeDataのopcode switchを直読し、8/13..17は本文0ならprocessCommandを呼ばないと確認。追加28行/2JVM/2入力entryの14組で空本文はpending READ66/AID241を保持して返信0、WTD本文ありは返信1/両pending0。既にunlockedの状態から同record内WTD(0,8)→WTD(32,0)はlockedで終わる（対照WTD(0,0)→WTD(32,0)も同じ）。preprocessWCC2は自動cursor保持条件でlocal8を落とし、後段lockへ古いunlockを蓄積しない。原典: DS5250.tokenizeData:940–1031/preprocessWCC2:2272–2323、`acs-footer-boundary-observations.json`。初版scratchはuseDBCSInUnicodeField未指定の初期化例外で不成立、明示true後の2成功runだけを記録した

- F46: rootがCodePage.hasMicroSymbolを直読し対応5CCSIDのうち37/273だけtrueと確認。追加80行/2JVM/2entry40組でμ/µ×normal/monocase×ordinary/Unicodeのtext/Host/返信/例外が一致（keyProcessedは除外）。37/273はμ→µ、monocaseでもµを保持。930/939/1399のnonUnicode ordinaryはlegacy wideの欄条件により入力拒否（text/Hostはnullのまま）、Unicodeではcanonical narrowのμだけU039Cへuppercaseしµは保持。PS5250.processCharacterOfInvalidHostCodeはaccented有効時U0178→?だけであり今回の未指定false条件ではidentity。根拠: PS5250.inputChar:2710–2750/insertChar:3093–3135/processCharacterOfInvalidHostCode:6501、CodePage.hasMicroSymbol:3746–3786、`acs-micro-input-observations.json`

- F47: rootがCodePage.uni2sb:1654ffを原典直読し、Unicode入力narrowのHost経路はWDSF用uni2dbと別と確認。5CCSID×65536unitを2JVMで全件一致、全正常値はu8。37/273はisolated surrogate2048unit、930/939/1399はlow surrogate1024unitでSource配列例外があり、数値sentinel-2として記録し通常scalar成功目標へ含めない。canonical narrow scalarでこれら例外を踏まない。μは930/939/1399でFE、1399EuroはE1であり既存uni2db tableの先頭byte流用は不正。F16/F20/F46の実field入力とは別のconverter観測でsubsetを照合する。初版全unit走査はsurrogate例外で中断し、その未完runは成功へ数えず、例外を分類した後の2runだけを記録。`acs-input-sbcs-fallback-observations.json`

- F48: 同じ初期化済みCodePageのuni2db全65536unit×5CCSIDを2JVMで一致確認。入力経路の37/273 U4E00/U3000は[6F,00]でWDSF fallback[40,40]と異なる。F16の実入力でも同値。受信用tableを入力wideへ無条件流用しない。例外はU000Eと37/273の全surrogate、DBCSのlow surrogate。実入力U000EはputSBCharのcontrol分岐でconverterを通らない。全値/例外sentinel-2は`acs-input-dbcs-fallback-observations.json`へ保存。補助scalarは本表の単unit呼出しでは扱わず、既存fullscalar codecとF16の実入力目標を使い、全UTF16を保持する

- F49: rootがputSBCharのsurrogate経路とCodePage.uni2db(low,high)を直読し、補助scalar1048576個×5CCSIDの全値を2JVMで一致確認。37/273は全て[6F,00]、930/939は全て[FE,FE]、1399は真正補助DBCS mappingを含む数値interval、ただしU10000E一件でSource配列例外（sentinel-2）。F16の2補助scalarの実field入力と一致。`acs-input-supplementary-fallback-observations.json`。初版検査の「全値正常」assertionは1399例外で失敗し、例外を分離した。UTF16片割れではなくfullscalarで索引し、例外はfixed Encodingへ閉じる。Source fallbackとnative保持すべきUnicode glyphを別ownerとして扱う

- F50: rootがF47–49 converter全表を、F16/F20/F21/F46の実Unicode field入力328行（48+160+80+40、2entryの全成功行）のText/cursor/Hostと機械照合し全件一致。補助pairはText high/lowをfullscalarへ復元、control0/14/15/28/30はputSBCharのconverter迂回を区別した。Source2JVMの繰返しやこの328行をnative test pass数へ加算しない。入力/受信表の違いが計測器の置換経路ではないことを異なる実consumerで確認した

- F51: rootがPS5250.checkDBCSField/checkSBCSField/processCharKeyStroke/inputChar/insertChar/setMDTを原典直読し、2entry×2CCSID×ordinary/Unicode×10FFW×6scalar×start/endの960行を2JVM一致、480entry組のstate/reply一致で確認（keyProcessed除外）。DBCS幅gateはSBCS gateより先。通常欄wide97、bypass5、AlphaOnly8、IO4、Kanaは追加文字種制限無し（Field5250.checkKanaShiftCharは常にtrue）、Digits36、Numeric9、Signed data16/sign17（NUL例外）。setMDTは常にmaster=true、旧FFW未MDT時だけphysical attr bitとFFWを立て、derivedrequires_exitのexit_readyを消す。charがlastへ書けた時にexit_ready/field_exitedを再び立てる。noncharacter dispatcher末尾がfield_exited=falseにするのでhelperの消去と混同しない。`acs-gates-edit-observations.json`。初版fixtureでSBA/属性と欄startを1桁取り違えたため破棄し、全row field start2をassertする形で2回取り直した
- F52: rootがDelete/Backspace/erase系:3833–3890/4219–4490/clearNonbypassFields:2482/eraseField:2501を直読し320行/2JVM/160entry組一致。DeleteはIO4を先に判定し、bypass普通欄はn4==0の最終判定で101となる。EraseEOF/Fieldはbypass5だがIOは許可。Deleteは通常cursor保持、Unicode trailはleadへ寄せ、Backspaceは前glyphを選んでDeleteし失敗時旧cursor復帰。EraseInputはmodifiedなnonbypass欄だけを消去しhomeへ戻す。全nonbypassを消すという旧設計の一般化を否定した。raw rowのkind1/2/3/4/5はDelete/Backspace/EraseEOF/EraseField/EraseInput。`acs-erase-edit-observations.json`。F51と同じfixture位置の初版を破棄して取り直した
- F53: rootがreserveRoomForInsert:4838ffを直読し、tail Null/space/busy×start/last×narrow/wide×2CCSID×ordinary/Unicode×2entryの96行/2JVM/48組一致。cursorがinclusive field endならtail空きがあっても18、busy tailでも18。Unicode wide挿入は残り空き1slotを2へ広げるsource例があり、一+ABCを物理宣言内に保持する。入力narrowの既存8byte codec一時所有とは別の編集費用である。`acs-insert-edit-observations.json`
- F54: F17を補足しUnicode欄のFFFF/U2000B/U10000Eを5CCSID×2entry30行/2JVM/15組一致。typed UFFFFはTwoで入るがSource READでは全てspaceになり、decl12/start2のdynamic endは9となる。supplementary TwoのSource end8とhigh unitだけの返信も再現。1399/U10000Eは実入力consumerでもSource配列例外となる。nativeはScalar(UFFFF)とWireUnitFFFF fillerを区別して保持し、例外はEncoding/原状態保持にする。`acs-edge-scalar-edit-observations.json`

- F55: signed insertの符号slotとlastDataを360行/2JVM/180entry組で確認（`acs-signed-insert-edit-observations.json`）。ordinary signedはlastDataの空きへ挿入でき、exit_ready/field_exitedを立てながらcursorはsignへ進む（overwriteの保持loopとは別）。Unicode signedはprocessCharKeyStrokeのinsert/overwrite分岐前にcursor>savedend-minus-signを5で拒否。成功後のUnicode end再計算はsigned減算を繰り返さないためlastData narrow挿入はfullendへ進みflagsを立てない。ordinary fullsignはNULだけcharclassを通るがinsertは18、それ以外は17。Unicode wideDigit(UFF13)をlastDataへ挿入するとSourceは旧minusをtrailで上書きして失うことを実測。rootの初期packet「insertもlastDataに保持」を撤回し、作者freeze前に上記へ訂正した。原典: PS5250.processCharKeyStroke:720–809/insertChar:3118–3228/reserveRoomForInsert:4838ff

- F56: signed overwriteをF55と同じ360条件で2JVM/180entry組一致確認（`acs-signed-overwrite-edit-observations.json`）。ordinary lastDataはcursor保持/exit_readyとfield_exited=true、ordinary fullsign NULは受理してsignをNullへ変えcursorをfullend+1へ進める。Unicode lastDataはnarrowでもfullsignへ進みflagsfalse、fullsignは全scalar早期5。wideDigit上書きは旧signを新endへshiftして保持するため、F55の符号損失はinsertだけでありoverwriteまで一般化しない。原典common callerの成功後Unicode end再計算を両branchで直読し、実測で確認した

- F57: signed Delete/eraseを120行/2JVM/60entry組で実測し、Deleteはsignも含むfullendまで詰める、EraseEOF/Fieldはsignも消去することを確認（`acs-signed-erase-edit-observations.json`）。F51のKanaについて、root初期packetが条件文の5だけを一般化した誤りを撤回。原典Field5250.checkKanaShiftChar:692が常にtrueで、960行のKana実入力も追加制限無しと一致するため、freeze前に作者へ訂正した

- F58: rootがPS5250.putSBChar/inputChar/insertChar/Delete/eraseを再読し、NLSPlaneがglyph shift/消去の対象に含まれない点を42行/2JVM/21entry組で実測確認。939 Unicode欄のNLS Begin/Endを置いた状態でlead/trail/後続narrow位置のDelete/EraseEOF/Field/上書き/挿入を実行し、全42行でNLSPlane位置は完全不変。`acs-nls-edit-observations.json`。NLSは入力glyphに追随する値ではなく、物理位置のformat metadataとして維持される。Nativeがこれを消去・移動するとSourceが残す情報を自ら失うため、旧wholecell一般化を訂正する

- F59: T5のnative実入力試験で、汎用codecは全角Ａ/３をCCSID37/273のASCII A/3へbest-fit変換しsubstituted=0を返すことを実測（既存genuine testへ4例を追加して確認）。逆変換は元scalarへ戻らない。一方F21/F55のACS入力はfullwidth値をTextへ保持しHost6Fで失う。plain入力の真正性をsubstituted0だけで認定せずround-trip一致も検査する。汎用codec API自体は変更しない。Source operator18はfit判定が符号化より先であり、960/96/360の独立数値試験が早すぎるnativeEncodingを検出したため、buffer計画の後へencodeを移した

- F60: standalone Rust probeでDBCS best-fitも確認し、930/939のU2014→pair444A→U2015、1399のU6805→pair51F1→U67F5をgenuine試験へ追加。対応する入力pairはF48の全表、表示scalarは20261115-native-display-datastreamのACS dbcs-display数値表でも一致することを照合した。Sourceにあるalias情報損失をnativeで例外拒否するD28と整合し、canonical scalar側は同pairで正常入力できることも試験する。Source/HACL実機操作の追加passとして数えない

### T6の原典再確認と追加観測

- F61: rootはPS5250.inputChar:2702–3091、insertChar:3130–3232、checkDBCSField:3236–3276、putSBChar/putDBChar/putSO/putSI:3334–3468、processCharKeyStroke:690–823を原典で再読。Only/Pureのnarrow拒否96、Eitherの切替位置制限96/97、切替時の全欄null化とSOSI生成、Openの局所prefix書換と挿入時の予約幅・進み幅を確認した。setMDTは実書換後、入力末尾SIの追加skipは次位置がFAの場合だけ。Onlyのoverwrite完了cursor=end-2はrequires_exit時の規則であり無条件ではない。37/273ではFCW82指定自体を無視する既存SFを維持する
- F62: rootはECLPSのIsDBCSChar/IsDBCS1stChar/IsDBCS2ndChar/IsSBCSChar/IsSOChar/IsSICharをjavap bytecodeで開いた。DBCSはroleの0xC0 maskが0xC0/0x80、SO/SIはhost byte0x0E/0x0Fで判定する。SBCSは非FA・非DBCS・非SOSI。PS5250.IsDBC00/IsInDBCSSubfield:3470はDBCSで、欄末尾までの前方走査でSOより先にSIを見つけることを必要とする。Broken等の役割を推測でpairへ扱わない
- F63: 自作offline probeの2CCSID（939/1399）×4mode×8初期pattern×8要求cursor×6操作×2候補scalar、character2経路を含む8,192行を2JVMで完全一致確認。character2,048組のafter状態はdispatcher専有keyProcessedを除き一致。24行のSource例外を含み、成功目標と区別する。FFW4000、SF start2/declared8、pattern一覧・操作・実beforecursorは数値fixture `crates/tn5250/tests/data/display-edit-dbcs.json` に単独所有、workには `t6-dbcs-observations.json` の行数/hash/条件だけ置く。要求cursorと実cursorはSource setterで変わりうるため同一視しない
- F64: FCW82とFCW90/91（4/176）の重複指定について、2CCSID×4mode×8要求cursor×6操作×2候補scalar、character2経路を含む1,024行を2JVMで完全一致確認。256組のcharacter経路もkeyProcessed以外のafter状態が一致。164行のSource例外は主に動的末尾を超えた要求位置でのdelete/eraseでありnative成功目標としない。初期endは全modeで5（declared8/start2）、OnlyのSO/SIは2/5、Pureは2–5の2pair、Either/Openはnull。wideではPureがUnicode分岐より先、その他はenforced Unicode分岐がOpen書換より先。narrowはDBCS gateが先。`display-edit-combined.json` のmode3/pos0/op0/scalar19968では、Either切替後にUnicode書込がSOを失わせ、hostが[0x45,0x41,0,0x0F]、DBCSが[lead,trail,trail,SI]となる。Only同条件は実cursorが3へ調整されSOは残るため、OnlyにもSO欠落が実測されたとは主張しない。これらはD7の破損を再現しない方針の根拠。work metadataは `t6-combined-observations.json`
- F65: rootはprocessDeleteChar:4219–4369、eraseToEOF_Work:4397–4470、eraseField_Work:2501–2557、processBackspace:3833–3892を再読。Only/activeEitherの消去はSOSI両端を残し、Pureはpair役割を残す。Open EraseEOFがrun内/SIなら消去開始点にSIを置く。Backspaceは隣接SOSIまたは直前pairを単位として移動し、孤立SOSI境界では101、先頭0では5。Sourceにあるtrail単独書換・Unicode役割残留は既存D7の成功目標ではない。F63/F64はネットワークを開始しないRAM内の観測であり、実機・Session・GUI・OS入力の合格には数えない
- T6追加探索: rootは役割判定のアンカー不足をECLPSのjavapで補ったためunplanned_lookups +1（既存累計3→4）。PS5250の列挙済み入力/削除/消去methodの再読とF63/F64観測はT6の指定範囲内。author側の追加探索は別途報告を合算する
- F66: combined mode1/pos3/op0/scalar19968/ccsid939は、実beforecursor5（SI）からwide overwriteし、afterHost[14,0,0,69,65,0,0,0]・afterDBCS[SO,lead,trail,lead,trail,0,0,0]、dynamic end6/cursor3となりSIを失う。F64の全行一致と2character経路一致に含まれる。D30はこの測定とEitherのSO欠落に対して、既存実在区切りの内側だけを編集する具体的な情報保持例外を定めた
- F67: Onlyの末尾完了を追加測定した。CCSID939、start2/declared8、FFW4040、cursor7に一を入力し、末尾SI9の後ろ10が既定FAか、SBA1/11のhostC1でFAを上書きしたかを比較。overwrite/insert×2経路×FA有無=8行を2JVMで完全一致、4経路組もkeyProcessed以外一致。FA有overwriteはcursor7/fieldExited・exit_ready=true、FA有insertはcursor10/両flag=true。FA無しは両modeともcursor9/両flag=false。従って一般Onlyを「最後pairを書けば常に完了・cursor=end-2」としない。SI skipとfullend到達、insert/overwrite別ループを反映する。単独fixture `display-edit-only-end.json` とmetadata `t6-only-end-observations.json`。D30のcombined構造保持例外は別に限定する
- F68: F63/F64の入力条件を欠落なく再構成するためbefore_either_activeを追加して、全9,216行をそれぞれ2JVMで再観測した。追加項目以外は全て既存観測と完全一致。Eitherは先頭SOのあるpattern1/4/5/7でactive=true、pattern-1/0/3/6でfalse（両CCSID）。pattern3/6は途中にSOSIがあってもinactiveであり、欄内のSOの有無だけでactiveを推定しない。fixtureへ項目を追記してmetadata hashを更新した。新しい成功試験9,216件として二重加算しない
- F69: combined欄へ自然cursorのまま一を4回入力する64行（2CCSID×4mode×2経路×4step）を2JVMで再現し、32経路組のafterもkeyProcessed以外一致。Pure/Openではcursor2→4→6→8→2、dynamic end5→6→7→8→9となり、最後は宣言8桁を4つの完全pairで満たす。Pure分岐は現在末尾の最後1slotからさらに1slot使って宣言内へwide展開でき、そこに情報破壊は無い。Onlyは第2入力でSIを破壊し、Eitherは初回SO欠落・次回で孤立leadが残るためD30の区切り保持例外を継続する。fixture `display-edit-combined-sequence.json` / metadata `t6-combined-sequence-observations.json`。4入力後のwrapはT7で統合する完了移動であり、T6のprivate seamへ完了扱いを渡すことと区別する
- F70: T6 Delete/erase executor用にrootがF65のmethodを再度原典で開き、役割とhostの判定を分けた。DeleteのSO/SIはDBCSPlane32/16で、隣接する逆区切りの場合だけ2桁除去、それ以外101。最後pairのDeleteは空SO/SIを残し、隣接SI/SOのDeleteは2区切りを除いてrunを結合する。追加の全run再正規化は無い。通常Only/activeEitherは両端を除く範囲、Pureは全範囲のdestination DBSC roleを保持し、末尾Host/Textをnullへする。Sourceの範囲条件はANDのため実効的に働かず、D7のbounded wholeglyph条件で補う。Unicode Delete分岐はこれらのmodeより前。EraseEOF dispatcherはOnlyまたは先頭hostSOのEitherでcursorがSOSIなら101。OpenのEOFはrun内またはSI上からなら消去開始点にSIだけ置いて左runを閉じる。EraseField/EraseInputはSOSIを新規復元せず、Only/activeEitherの両端を消去対象から除外する。Sourceの残留Unicode roleはD7で再現せず、NLSはD27どおり物理位置へ保持する
- F71: F69で正常にwide占有が伸びた直後のPure/OpenをDelete/Backspace/EraseEOF/EraseFieldで検査する256行を2JVMで再現。keyDownと各直接helperの128組はkeyProcessed以外のafterと例外が一致した。56行は末尾外のSource例外で成功目標にしない。Pureの先頭一入力後はdynamic input_len5（start2/end6）、既存null pairの後ろに未入力の単一null桁があるが、Sourceの先頭Delete/EraseEOF/EraseFieldは全て受理しHost/Textをnullへ戻せる。全rangeが偶数pairかどうかを要求するnative complete_pairsは、この正常入力後の回復操作まで101で弾くため不適切。`display-edit-after-wide.json` / `t6-after-wide-observations.json`、root直接回帰 `pure_unicode_accepted_wide_can_be_deleted_or_erased` の初回失敗を確認してから修正する。Source残留Unicode roleの再現はD7で要求しない
- F72: nonUnicode OnlyのSOSIをhost WTDで全NullにしたF63 mode1/pattern0では、SourceはDelete/EOF/Fieldを受理しMDT/masterを立て、区切り不足自体を不正とはしない。さらに空値対称性で範囲誤りを隠さないよう、Host C1..C8（ABCDEFGH）でSOSIを上書きした12行（2CCSID×3操作×keyDown/helper）を2JVM再現、6経路組もkeyProcessed以外一致。start2/cursor2/len8に対しDeleteはBCDEFG・Null・H、EOFはNull×7・H、FieldはA・Null×6・Hとなる。SourceはOnlyの末尾を予約して移動/消去範囲から除き、Field時は先頭も除くが、EOFは実cursorから。これは既存文字の半分を壊すケースではなく、all-Nullだけの特例では不十分。数値fixture `display-edit-only-no-shift.json` / metadata `t6-only-no-shift-observations.json`
- F73: explicit FCW82無しの通常欄にもDBCS sessionのhost inline SOSIが届く条件を原典と測定で確認。SF start2/len8/FFW4000/Unicode無し、Host[14,69,65,15,0,0,0,0]のCJK先頭3でA入力するとSourceは[14,15,193,64,0,0,0,0]/cursor5、EOFは[14,15,0,0,0,0,0,0]/cursor3。Source checkDBCSFieldはwideだけ97で制限し、narrowのSOSI編集やEOF閉鎖はDBCS mode指定有無に依存しない。2CCSID×lead/trail×2操作×2経路=16行を2JVM再現、8経路組一致。trail位置でSourceがpairを壊す行はD7で成功目標から除外。modeNoneの既存受信inline runをedit.rsのmode!=NoneゲートだけでT6処理から除外するのは不適切。`display-edit-default-inline.json` / `t6-default-inline-observations.json`
- F74: T6の5CCSID entry検証を穴なくするため37/273/930/939/1399×4DBCS mode×A/一×2経路=80行を2JVMで再現、40経路組もkeyProcessed以外一致。37/273のFCW82は全て無効、AはSBCSで受理。一はTextに残るがHost111（0x6F）へ置換されるためD28のnative Encoding拒否目標へ分離。930/939/1399はOnly/PureでAを96拒否し、Either/OpenでAを受理、一は4modeで真正pair4541を保持する。37/273以外のwide受理、全CCSIDのnarrow/gate、無効modeと情報保持例外を別々に検証する。fixture `display-edit-five-codepages.json` / metadata `t6-five-codepages-observations.json`
- F75: mutationでPure Unicode delegateを外してもFour回帰は別のFour guardが守るため、One→Twoのsuffix保持を追加確認。SourceのWDSF投入を試みた初期probeはbefore文字がA/BでなくNullのままで、初期状態assertで不成立を検出したため**無効として除外**。DS5250.processWSFOrder/load5250Extensionを原典で再読したが、このprobeのWDSF受信成立は未確認のまま。代わりに既存PS5250.putSBCharでA/Bをseedし、before Text65/66をassertしてPure+Unicode1200/start2/declared8で一を入力する4行（939/1399×keyDown/helper）を2JVM再現、2経路組一致。SourceはBも上書きし、nativeはD7/D25の一glyph置換としてBを保持する。Source setupはPS直接操作、native試験も等価なprivate PS glyph setupであり、WDSF受信照合と混同しない。`display-edit-pure-width-loss.json` / `t6-pure-width-loss-observations.json` の4行は情報保持意図差で完全一致へ加算しない
- T6追加探索更新: F75のSource WDSF不成立調査で列挙アンカー外のDS5250 WSF extension loaderを開いたためroot unplanned_lookups +1。T6 root計2、work累計5（author0）

- F75 setup補足: PureのWDSF投入を試みたprobeではA/Bが独立glyphとなる期待初期状態が成立せず、その経路の原因・到達性は未確認とした。初期状態不成立のprobeと、その不成立testをbaselineにした変異batchは無効として除外した。PS直接seed経路だけをF75の証拠とし、全変異の前に25試験baseline成功を必須化する
- T6追加探索最終集計: ECLPS role判定1、DS5250 WSF extension loader1、短欄のscreen FieldSpec creation検査1、WDSF初期状態のtext producer検査1。root計4、author0、先行work内累計3と合算してunplanned_lookups=7。途中記録の累計4/5は当該時点の値であり、この最終集計へ同期する

### T7 原典と追加観測
- F76: rootはPS5250.moveCursorWithMandFillCheck:1630、processCharKeyStroke:690–823、Field5250.checkMandatoryFillField/isAllNulls/isFieldFull:636–670とcheckModulus:720–779を再読。Charのwrite/MDTの後で自動次欄移動のmandatory→modulusを検査する。12行（6状態×keyDown/helper）を2JVM再現、6経路組もkeyProcessed以外一致。mandatory初欄start2/len3の[A,0,0]末尾4へB入力は[A,0,B]/MDT・master=trueを保持しcursor2へ戻りoperator20、[A,C,0]なら全埋まりcursor8へ進む。Mod10の[1,2,0]に3を入力した場合も[1,2,3]を保持しcursor2/operator21。Rejectは文字入力全体のrollbackではない。Tabではmodified partialが20、unmodified partialとmodified allNullは離脱可能、Tab失敗でも元欄exit_ready=trueになる。`display-move-acceptance.json` / `t7-move-acceptance-observations.json`
- F77: rootはPS5250.processCursorMove:3772/processTab:3816/Home:3907/Backtab:3942/Newline:4005/EndField:4490を原典で直読。Leftでfield_exited=trueかつ欄内ならflagをfalseにして移動しない。通常方向移動は上下または端からの左右で元欄exit_readyを立ててからmandatory検査。Tabは元欄flag、Backtab/Newlineは選択先の欄flagを立てる（移動拒否時のcursor復帰とも区別）。Home同位置はRecordBackspace AID経路、他位置はhomeのSOを飛ばしてguard。Endは現在行内のfield.getEndPositionを使いmandatory離脱guardを呼ばない。flags/footerやnoFFTでのsource例外をpure readonly navigationで代用しない
- F78: rootはPS5250.processDupFM:4040/processFieldPlusMinusAndExit:4142/performRightAdjustFill:1658を直読。FM63698はHost1E、Dup63699はHost1Cを欄末尾まで、Only/Pure/Either-activeでは専用wide control経路。Openは先頭（先頭SOの次）だけ許可し、FFW許可無し/位置違いは25。FieldMinus63695/Plus63696/Exit63697はIO4→mandatory-entry33→fill20→minus種別22、ExitでOnly/先頭SOのEitherのSOSI位置は101。field_exited=falseならEOF消去、exit_ready=falseなら右寄せとruntime flag更新、signed minusは末尾'-'、plus/exitはsign消去、NumericOnly minusは末尾low nibble+D0。移動はguard helperを呼ばず、auto-enterはAID intentへ渡す。Unicode roleを動かさないSource右寄せの情報破壊は既存D7の非目標

## F79: End と上下移動の位置（T7 追加観測）

- 原典 PS5250.processEndField / Field5250.getEndPosition と ECLPS.moveCursor を直読し、独立 JVM 2 回・keyDown と個別 helper の 2 経路で確認した。数値 fixture の所在・件数・hash は `t7-cursor-observations.json`。オフライン合成画面であり実機・Session・GUI の確認ではない
- End は行末で切らず宣言末まで検索する。start=2 length=90、位置85に A、cursor=3 では86へ移動した。Unicode start=2 length=8、dynamic end=5、位置9に H を置いた場合は9へ移動した。mandatory modified 欄でもこの End は離脱検証を呼ばない
- Unicode wide を82/83に置き origin=3 から Down/Down/Up/Up。CCSID37/273 は83,163,83,3（hint は全て0）、939/1399 は82,163,82,3（hint は83,0,83,0）。移動開始位置が Unicode 欄外の場合、非DBCS session は着地点の Trail を補正しない
- End 4行、vertical 8行を各2 JVMで一致確認。helper の keyProcessed は呼出し経路に依存するため一般化しない

## F80: checksum の既存 kernel と editor 境界

- Field5250.checkModulusField/modulusCheck を直読し、mod10/11 ×9 vector ×直接 checker / PS 離脱 guard の36行を独立 JVM2回で照合、全一致。fixture は `t7-checksum-observations.json` 参照
- [FA,FF,FE] は両方通過、[F1,F4,F0] はmod11のみ通過、[F1,F2,F3] は両方拒否。長さ1の[FA]は両方通過。全Null、invalid低nibbleを含む場合も数値 fixtureへ記録した
- 既存の静的 kernel の clamp/complement 算術は保持する。editor の外側は長さ1以下を通過させる。MDTなしやallNullを理由に checker 呼出しを省略しない。実機の確認ではない

## F81: Field Plus/Minus/Exit と Dup/FM の SBCS 観測

- PS5250.processFieldPlusMinusAndExit / performRightAdjustFill / processDupFM を直読。12 FFW ×5 key ×2 route の120行を独立JVM2回で一致確認、例外0。セットアップは fixture のinitial_bodyに保持。メタデータは `t7-field-exit-observations.json`
- start2 length4 の [1,2,Null,Null]、cursor4。blank fill は [space,space,1,2]、zero fill は [0,0,1,2]。Signed Minus は [space,1,2,-]、Signed Plus/Exit は [space,1,2,Null]。NumericOnly Minus は末尾HostをD0にし、既定TextはCCSID37の U007Dになる
- Dup/FM enableなしは拒否、FFW5000ではFMがHost1E/Text003Bを1セル、Dupは残りをHost1C/Text002Aにして次欄へ進む。keyDown の fieldExited footer とhelper直呼び出し差はそのまま保持する
- mandatory entryは未修正または先頭で33。mandatory fillは未修正なら許可、Signedの明示exitには例外がある。checksumは明示exitで再検証しない。DBCS/Unicodeの操作をこのSBCS観測から外挿しない

## F82: 上下の希望位置 hint の寿命

- ECLPS の setCursorPosition / SetCursorPos / setCursor / clearScreen / setSize の bytecode、PS5250 の各移動と Save5250 の構築・restore、DS5250 のCU/CF/IC処理を直読した。合成hint83を使った14操作×2 run slotの28行、独立JVM2回で一致し例外0。Home/End/Newline/CharacterAutoNext/Tabの5操作はkeyDown/helperの別経路、残りは同経路反復であり別経路と数えない
- Home/End/Newline/CharacterAutoNext、protected位置設定、direct geometry changeは83を保持。public SetCursorPosとsetCursorは0。clearScreen/CUも0。CFは83。IC+READの未完了経路ではcursor4のままhint83を保持した。IC活性化後のカーソル変化はこの経路で未確認。DSの原典はsetInsertCursor/setCursorPositionを呼びhintをclearしない。ECLPS.setCursorが0にすることをDS ICの挙動へ読み替えない
- Save時83、現状態163に変更後restoreしても163。Save5250にhintは保存されない。nativeのprivate Controlsへoptional hintを置き、save snapshotに追加しない。CUではclear、CF/IC/復元では現在値を維持し、NativeSave v2の形式を変えない
- 数値データと条件は `t7-hint-observations.json`。実機の確認ではない

## F83: DBCS / Unicode の明示 exit・FM

- F78原典に対しCCSID939/1399 × Only/Pure/Either/Open ×Unicode無/有 ×blankfill無/有 ×Plus/Exit/FM ×keyDown/helper の192行を独立JVM2回で一致、例外0。各initial_body適用後にU4E00をkeyDownで投入し、その直後のcursorで操作。fixture/shaは `t7-wide-exit-observations.json`
- 通常Only/activeEitherのblankfillはSO/SIを残し内部をU3000の組で埋め右寄せ。Pureは欄全体を組で埋める。Openのblankfillは無効。FMはOnly/Pure/activeEitherではHost1EのpairとText FF1B。Openは先頭条件を外れており25となる
- UnicodeとOnly/Eitherが重なったSourceのright-adjustはUnicodePlaneを移動せず、物理片割れを残すケースが再現した。Pure Unicodeでも右寄せ後の末尾U4E00が1セルだけになる。これらは数値観測として保存し、D7/D30/D32のwhole-glyph保持を破棄するnative一致目標にはしない
- このmatrixにはDupとMinusを含めず、未測定の組合せを合格と扱わない。Source FMが動的endから次欄へ出ることとnativeの固定SI保全による拒否を区別して後続reviewに示す

## F84: wide Dup の追加観測

- F83と同じ初期条件でキーDupだけを追加、Unicode無32行/有32行、各2JVM一致、例外0。`t7-wide-dup-observations.json`参照
- 通常Only/activeEitherはSO/SI内の残りをHost1C1C/TextFF0Aのpairで埋め、Pureは残り全域を同pairで埋める。次欄cursor12、元欄exit_ready=true。Openは先頭条件を外れるので25、既存値とcursorを保つ
- Unicodeの重複role/片割れを含むSource状態はD37に従い保全例外として扱い、exact-match目標へ混ぜない。autoEnterはこのfixtureに含まない

## F85: DBCS zero fill は blank fill と同じwide space

- F83のblank FFW5006をzero FFW5005へ変更しPlus/Exitを確認。CCSID939/1399 ×4mode ×Unicode無/有 ×2key ×2routeの64行を独立JVM2回一致、例外0。4planeは対応するF83 blankと全行一致
- Only/Pure/activeEitherはzero指定でもU3000 pair（Host4040）を用い、Openは右寄せしない。FFWの違いそのものとMDTは同一と扱わない。Unicodeの破損観測はD37保全例外のまま。メタデータ `t7-wide-zero-observations.json`

## F86: auto-enter のAID受け渡し

- F81のFFWへ0080を足し、同120行を独立JVM2回確認、例外0。Captureの送信byteも合成RAM内で捕捉。`t7-auto-observations.json`参照。ネットワーク接続やホストの受理ではない
- 成功したPlus/Exit、Signed Minus、enabled DupはcursorをdynamicEndへ置きEnter（F1）の返信を生成して施錠する。enabled FMは1セル進み未完了なら返信なし・未施錠。失敗Minus22、非enabled Dup/FM25はerror packetを生成する
- T7 private helperはここでAid Enter意図を返すだけとし、返信/施錠/error packetはT8の同一dispatcherへ一元化する。通常欄の次欄cursorとauto-enter後のend cursorを取り違えない

## F87: Newline の選択先と失敗後のready

- PS5250.processNewlineとFFT5250.nextNonByPassInputFieldPosを再読。CCSID37/939 ×6scenario ×keyDown/helperの24行を独立JVM2回で一致確認。`t7-newline-observations.json`参照
- 次row=80が同一欄内ならmandatory modified partialでも80へ移動してその欄ready=true。別欄start82なら82を選ぶ。元欄mandatory partialで離脱失敗するとcursor2/error20へ戻るが、selected欄82のreadyはtrueとなり元欄readyはfalse
- 最終rowの1919からは先に数値をmoduloせず、FFTの後続検索から先頭欄2へwrapする。欄が無ければ元cursor4へ戻り成功処理済み。次row80がUnicode wideのTrailなら、CCSID37/939とも81へ補正してその欄を選ぶ（移動開始位置は欄外4）
- Host/role述語のみSizeでwrapすることと、FFTのraw数値比較を混同しない。希望位置hintはこの操作自体ではclearしない。Sourceのloopに不適切なcycleがあってもnativeは累積Workを保ち無限に回さない

## F88: NumericShift は Minus の許可対象ではない

- Field5250.isNumericShiftField/isNumericOnlyField/isSignedNumericFieldとPSのMinus gateを直読。FFW0700 bitsの0200/0300/0700を区別する。許可はNumericOnlyとSignedだけで、NumericShiftは22
- F81のFFWを4200へ変え、MinusのkeyDown/helper2行を独立JVM2回で一致確認。Hostとcursor4は保持、error_help=true。メタデータ `t7-minus-shift-observations.json`。error番号22は原典の分岐から確認し、fixtureのhelpフラグだけから番号を推定していない

## F89: 初回native診断で見つかったHome/BackTab/Endの境界

- rootの原典再読でHomeの元欄ready設定、Home/BackTabのDBCSsession gate、End欄外の選択処理不足を見つけた。PS5250該当3methodを再読し、20行のkeyDown/helperを独立JVM2回で追認した。`t7-caret-boundary-observations.json`
- home7・HostSO7・origin9ではCCSID37は7、939は8へ移動し、元欄ready=true。origin8からBackTabでは37は8・同欄ready、939は前欄2へ移動し前欄readyとなる。Homeは同homeでAIDだけを発行する枝にはready設定を含まない
- Endは欄外origin5から次欄82の文字末83、origin1900から先頭欄の文字末3へ移動する。欄無しはorigin5のままでerror-helpなし。欄外をoperator5へ置き換えない
- 初回native試験はcompile成功、lib154件中153pass/1fail、integrationは未実行で停止した。1failはmandatory entry33がMinus22より先行するSource規則を期待値が取り違えていた。これをnative製品の合格とせず、修正後に再実行する

### F89補足: BackTab の二重減算を避ける内部契約

Source PSはSO lookbehind後のn-1をFFT.previousへ渡す。一方nativeの共有previous_field_withはcandidate.start < position、progress時はcurrent.start == positionで判定し、減算前cursorを入力とする。SourceFFTのcandidate.start <= argument、current lookup(argument+1)と同値であり、nativeにn-1を再度渡してはいけない。これはSourceの別引数や省略引数という意味ではない。rootがscreen/reference.rsの実物とSourceFFTを再読しF89観測と照合した。

## F90: 大画面由来hintを通常画面へ復元した後の方向キー

- F82は同一geometryのSave5250局所復元だったため、Save5250Net.restoreNetNulls/restoreNetPlanesとDS restore入口もrootが直読した。網羅していたと読み替えない
- 自分で生成したSource network保存をRAMだけで復元。保存時hint83→大画面で3000→通常1920へ復元しても3000。direct geometry変更を別経路とし、各keyDown/helper、CCSID37/939、Up/Downの16行を2JVMで一致確認。opaque snapshot bytesは出力も永続化もしていない。メタデータ `t7-restored-hint-observations.json`
- 非wide CC37はhintを使わず触らない。origin4/2からDown84/82、Up1844/1842、hint3000のまま。wide CC939はDown40/hint0。単なる(origin+cols)%Sizeではなく、origin>=lastRowStartならorigin%colsとなる
- wide UpはSource cursor2920/hint0となり、activeSize1920を越えた。12行の有効な結果と4行の範囲外Source結果を分ける。nativeでは範囲外cursorを公開・commitせず固定InvalidAddressでtransaction rollbackする。Sourceが範囲外へ出ることを通常成功目標にしない

## F91: Character auto-enter も明示完了と別に確認する

- F86は明示キーのauto-enterだけだったため、PS5250.processCharKeyStrokeのinsert/overwrite両branchをrootが直読し32行を2JVMで一致確認。CCSID37/939のplain/Unicode、939のOnly/Pure/Either/Open。seedとinitial_bodyをfixtureへ保存。`t7-character-auto-observations.json`
- normal Plain最終1文字はcursor5、UnicodeのABC後一はcursor6でAID。どちらもinsertは今回の最終位置で拒否しAIDなし。DBCS4modeはinsert/overwriteとも最終wide後cursor9でAID、insert時元欄ready=true、overwriteはfalse
- T5/6の非auto欄の最終cursor/exit_flagを変更する根拠にはせず、T7のauto-enter受け渡しで本結果を検査する。F86にも正確なinitial_bodyを追加したが観測結果は変えていない

## F92: 明示exitのmandatory fill失敗は先頭へ戻す

- F81にはFFW4807のmodified partial明示キーが無かったため、rootがSource processFieldPlusMinusAndExitを再読して10行を2JVM/keyDown-helperで追認。FieldMinus/Plus/Exitは20を通知しcursor4→2、値保持。enable無しFM/Dupは25でcursor4のまま。メタデータ `t7-explicit-mandatory-observations.json`
- Sourceの20枝はcursor=field.start、DBCS sessionかつ開始cellのDBCS roleがShiftOut(32)のときだけ+1。Hostbyte14だけでは判定しない。通常離脱guardのcursor補正と同一視しない

## F93: auto-enter要求とAID自身の検証を混同しない

- rootがPS5250.processAID/processAIDCode(541–626)を直読。F86 scenario8 FFW4087のPlus/Exit（4行）は明示完了がEOFを受理してEnterを要求した後、AID側のmandatory fill再検証で20・cursor2になる。T7 private helperのAid Enter/cursor5とSource最終cursor2を直接同一視しない
- T7ではこの4行をpre-AID意図として扱い、実際のerror packetとcursor2はT8へ渡す。残るSource after-state一致目標と、この原典手順に基づく途中時点の目標を分ける
- Dup/FMの完了では、autoEnterならAIDへ渡し、非auto時だけ元欄readyをtrueにする。F86はこの差を含む。Character insertでのautoEnterはfield end cursorとready=trueを要求する（F91）、非auto欄のT5/6規則へ一般化しない

## F94: Openの許可先頭でのDup/FMは書込先とcaretが異なる

- Source processDupFMのn3（書込先）とcursorをrootが再読。F83/84ではOpenの先頭外で25になる行しか無かったため、許可位置を32行・2JVM/keyDown-helperで追認。CCSID939/1399、Unicode無/有、empty/seed一、FM/Dup。`t7-open-control-observations.json`
- HostSOがstart2にあるOpenでは操作cursorは3だが、書込先はfield start2。FMはHost1Eを2へ書き、元cursor+1の4へ進む。後続のwide pairを残す。Dupはfield start2から末尾までHost1Cで埋め次欄へ進む。先頭SOを誤って残すnative planはwireの制御位置を変える
- Unicode seed一のFMはSourceが片割れroleを残す。D7/D37のnative whole-glyph置換を維持し、この4行を通常Sourceのplane完全一致へ混ぜない。他の28行と区別する

## F95: T8のdispatcher・AID・Resetの一次再読

- rootがPS5250.keyDown235–540/processAID541–626/setErrorCode631、ECLPS.reset bytecode12716、PS clearErrorMode/clearSysreqMode/clearErrorDuringSysreqMode877–913、FFT mandatory339–362/cursor-to-input648–750、DSsendAid2580–2740を現物で再読した。以下は原典で確定した手順であり、新しい実機合格ではない
- locked例外はerror_mode時のReset、Insert、SysReq、Attn。TestRequestは別のkey63694でありlocked例外ではない。help中はReset/arrowsだけhelp解除とmessage subset復帰、他は早期抑止。error_mode中の文字/編集系はAlarmだけで早期抑止し、他の入力はHelpを除いてerror/messageを解除して進む
- dispatchへ到達したnoncharはfield_exited=false。lock/help/errorの早期returnはこのfooterを通らない。processed時だけcursor_move_inputを実行してhintをclear。通常AID/Insertはprocessed=false、Resetはtrue、global mandatory entry違反のcursor移動はprocessed=true
- AID検査はcurrent mandatory20→modified signed/right-zero/right-blank未完了32（explicit exit bit単独を含めない。F101で再確認）→modulus21→global mandatory entry7。SOH-PFはglobal7だけを免除する。検査全体をskipする通常codeは3D/F8/F3/BDとhigh priority F2/FB。PA/Printのprefix-only送信と検査免除を混同しない
- READ無し通常AIDはpendingへ保持してlock、READ有りは既存serializerで返信しpending_read/read_pendingだけ解除。pending_aidはqueued footer側でclearする。Attnはflag1=40/op0/empty・lock維持、TestRequestはflag1=02/op0/empty・lock、operator/errorはflag1=01/op0/two bytes・lock維持。SysReqはT9までnative明示未対応
- Reset自身はinsert=false、許可されlockedならunlock。help/messageの解除は先行gate/PS helperのsubset。現在のcursor/master/ready/hintを初期値へ再生成しない。message無しのoperator help解除をNotAwaitingMessageにしない
- WEC initKeyboardはerror_mode=trueではunlockし、後続WTDが無ければnative Pending無しのmessage状態になる。従ってHostErrorによるAlarm抑止は実際に到達可能であり、Locked/AwaitingHelpと別の理由が必要


### F96: T8 ErrorText・SOH-PF・cursor-to-inputの独立合成観測

- rootが現物DS5250.processWriteErrorCode/sendAid/isSOH_PF、PS5250.performMandatoryEnterFieldCheck、FFT5250.moveCursorToInput/scanCursorable/addFieldToFFT、Field5250 constructorを開いた。自作probeを別々のfresh JVMで2回実行し、ErrorText24行、mandatory8行、footer128行の各JSONが完全一致した。合計160はSource観測行でありnativeテスト合格数ではない。fixtureはcrates配下だけが値の所有元で、`t8-primary-observations.json`に条件・hash・除外を残した
- WECはleading ICの3byte、その後の属性1byteを除き4byteをcapture。通常受信経路は短い1/2/3byteを0で補う。直接exact-array経路では部分上書き後例外になるためnative目標から除外。extendedの位置範囲はcaptureのIC/属性除外規則を変えず、先頭ESCでは旧ErrorTextを保持する。途中ESCから次commandまで読むSource挙動はbounded native所有に持ち込まない
- Helpはerror表示を解除してからErrorTextのlow nibble pairをflag1=1/op0で返す。messageとErrorTextの寿命は別であり、解除時に4byteを消すと返信が変わる。全四桁payloadは通常/IC/属性/extendedで別経路一致、短いSource例外と後続command盲読は区別した
- mandatory start2+未入力+master=trueでは7/cursor2/processed=true。SOH-PF F1はbyte7 bit0で、検査helperによるcursor2/processed=trueが残り、7の代わりにprefix-only F1を送る。maskを見てhelper全体をskipしてはならない
- Source public FFT APIへattribute位置-1を与えるとstart0fieldは受理されるが、mandatory helperは返値0を未検出と混同する。nativeはOptionで違反位置0を保持する。wire SF末尾wrapによるprobeはfieldを作れず除外したため、この観測は内部API合成であってhost/live受理を証明しない
- SOH cursor_move_input有無×4方向×8位置×public keyDown/primitive+footerの128行はcursor/processed/hintが別経路で一致。入力field外のtargetは同row候補から表順に走査し、垂直は同row左右候補の距離tieを右にする。processed時のfooterはhintをclearし、通常narrow矢印helper単体と寿命が異なる
- 初回probeの必要プロパティ不足・後続WTDのcontention待ちは計測器の不備として破棄し、プロパティを既存own harnessと揃え、待ちは所有workerをHelpで解除した。通信・credentials・時間/速度・host合格の測定は行っていない


### F97: lock/error/helpの優先順を72合成入力で再確認

- 同じSource現物のkeyDownへnormal/locked/WEC/WEC+locked/operator-help/operator-help+lockedの6状態×12入力を与え、fresh JVM2回の72行が一致。`display-input-gates.json`だけが値を所有し、`t8-gate-observations.json`にhash/条件を記す。これは同一dispatcherの反復であり、別入口の裏づけはF96と既存sequence/entry観測へ分離する
- locked&&!error_modeではResetも抑止される。error_mode+lockedではResetがunlockしてerrorを解除する。Insert/Attnはlockを保ったままerrorを解除し得るため、その次のResetが抑止される組合せを許す。locked gateはhelp gateより先である
- unlocked operator-helpではReset/方向だけ解除して続行し、Insert/Attnを含む他入力はhelpを維持して送信しない。WEC error表示中の文字/Delete/Eraseはerrorを維持して早期returnする。Alarmはこのprobeのcapture対象外で、原典keyDownの手順から確認した効果である
- 72はSource観測行数でありnative pass数ではない。速度・実機・Session・GUIの合格へ広げない


### F98: 空rowを跨ぐvertical footerは最初のflat targetを距離基準に保つ

- F95/F96の「同rowの左右候補比較」という説明だけでは、候補rowが変わった後の距離基準が省略されていた。rootがFFT5250.upDownInput696–721を再読し、候補rowを進めても引数nが変わらないことを確認した。candidateの左右位置との比較は元のflat targetを用いるsigned差で、各候補rowの同columnへ基準を移さない
- F96のfooter setupからfield164を除き、cursor326/486/1919×4方向×enabled2×entry2の48行をfresh JVM2回で取得し完全一致。publicとprimitive+footer間もcursor/processed/hintが一致。値は`display-cursor-input-gap-footer.json`単一所有、条件/hashは`t8-footer-gap-observations.json`
- Up前cursor326はtarget246(row3col6)となり、空rowを経てrow1のleft85/right90を比較し90へ移る。候補rowの距離へ直すと85になりACSと違う。cursor486 Upも90。nativeはSourceの有効範囲内の手順へ合わせ、これを勝手なnearest改善にしない
- この48行は新しいnative pass数ではない。F96の160とF97の72はその時点の独立観測数のまま保ち、T8新規Source観測累計は280行となる


### F99: narrow左右はwide hintを触らない

- rootがECLPS.moveCursorの実bytecode12962以降を開き、PC35–50の分岐を確認。DBCSsessionまたはisUnicodeFieldLengthEnforced(cursor)のwide branchだけ左右でhint0を書く（PC193/282）。narrow branch PC521以降の左右552/590はcursorだけを書き、hintを変更しない
- F96/F98の2fresh JVM×keyDown/direct+footerのnarrow観測176行も、SOH未指定では4方向すべてhint83を保持する。native初回実装の左右Noneとは矛盾するため、旧D36の無条件左右clear主張をD44で撤回。Source値を書き換えたり期待値を弱めず、実装を訂正する

### F100: 同じoperator拒否でも実行stageでprocessedが異なる

- rootがPS5250.processBackspace3833–3886/Delete4219–4360/EraseEOF4373–4388/EraseField4472–4483/DupFM4040–4137/FieldPlusMinusAndExit4142–4217/CharKeyStroke744–823を現物再読し、自作probe16行をfresh JVM2回で反復、完全一致した。fixture単一所有は`display-input-processed.json`、条件/hashは`t8-processed-observations.json`
- 欄外Delete/Backspace/EraseEOFはoperator5でもprocessed=false/hint83。EraseFieldの同じoperator5はprocessed=trueでSOH footer有効時hint0。FieldExitのmandatory-entry33とDup許可25はprocessed=false
- 部分入力[A,0,0,0]へ末尾Bを受理した後、通常の欄離脱mandatory20はprocessed=false/hint83。autoEnterからAID mandatory20は同じaccepted B/cursor2/operator20でもprocessed=trueでSOH有効時hint0。公開Rejectedからstageを推定してはならない
- 16行は同一dispatcherの2fresh反復。別入口の根拠はF96/F98のdirect primitive+footerと現物helper読解へ分離する。Alarm/速度/通信/host/GUIは測定していない。T8新規Source観測累計は296行となる


### F101: prefix/PF AIDもcurrent検査を行い、explicit exit bit単独は32にしない

- 変異でPA1 current検査をskipしても既存試験が通ったためrootがPS processAIDCode現物とFfwの共通helper差を再確認した。Sourceの32条件はsigned/right-zero/right-blankだけであり、native Ffw::requires_exit()は別の明示FIELD_EXIT_REQUIRED bit40も含む。AIDでのhelper流用は過剰だった
- modified mandatory fill/rightzero/explicit exit-only/Mod10 invalidの4欄×PA1/PA2/PA3/Print/SOH-PF F1の5Aid×keyDown/processAIDCodeの2経路＝40行をfresh JVM2回で取得し一致。各rowの実受信initial_bodyとseed Character1でexit_ready=falseにしてからAIDを測った。最初のseed無し試行はhost宣言がready=trueで32を識別できなかったため破棄した
- mandatoryは20、rightzero未完了は32、Mod10は21。explicit exit-onlyはready=falseでも正常prefix返信。SOH-PF F1とPA/Printのprefix-only性はcurrent検査の免除ではない。数値値の所有元は`display-aid-current-checks.json`、条件/hashは`t8-aid-current-checks-observations.json`
- native Source契約を先に実行して赤を確認（`/tmp/ts5250-input-t8-aid-current-red.log`）。AID ownerだけ条件をSourceへ限定して修正し、共通Ffw::requires_exit()や編集規則は変えない。296行に40行を加えT8新規Source観測累計336行。実機/Session/GUI/速度の合格ではない


### F102: Sysreq中のWTDは待機し、入力X/Enterの後に続行する

- rootがDS5250.checkContention3282–3299、PS.saveMsgLinePosition3653を現物直読。SysreqもMsgLinePosを保持するのでWTDは背景で待つ。自作bounded workerでGDS/direct processCommandの2経路×fresh JVM2回を測り、2行が完全一致。待機中keyDown X/Enterは受理され、flag4/op0/bodyE7送信→Sysreq解除→WTDのB書込が続行した
- `display-sysreq-contention.json`が値の所有元。worker待機/終了timeoutは測定成功に数えない。旧designの固定Pending inputBusyと「WTDはoverlay」の組合せをD46で撤回する。通常message待ちの入力Busyを緩める根拠ではない

### F103: Sysreq lifecycle152行と二つのformat owner

- 原典PS.processSysreq3890/saveScreenInfo3676/restoreScreenInfo3714/clearSysreq877/clearErrorDuring898/processReset4032、DS.CU1435/CF1460/WEC1515/sendAid2580/restoreNet2831、Save5250 constructors/restoreをrootが直読。Source normal/alternate×lock2×host-entry2×19scenario＝152行をfresh JVM2回で一致確認。キーは両方keyDown、host commandのGDS/direct経路であり二つのキー入口と誤記しない
- openはmessage row全幅をblank、旧global FFTとplanesをtype3退避してPS FFTだけ新設、FFW4000/attr34/len(cols-2)/start(base+1)の一時欄、cursor/homeをそこへ、unlock、insert/pendingREAD/Aid/SBA/DS flagsはlive保持。再Sysreqは新snapshotを作らずno-op。Resetはsuper.reset→error→Sysreq→errorDuringの順で、snapshotのinsert/lockが戻るためReset後insert=true/locked=trueも正しい
- ordinary他Aid（Attn/TestRequest/Helpを含む）はSysreq復帰→復帰lockをerrorDuringへ保存→operator6。欄外文字operator5はSysreqを復帰するがerrorDuringを新設しない。WEC→Sysreqは通常error messageを先に解除してから一時欄を作る。単にmessage Someで一律NestedMessageへしてはいけない
- DS側host FFTとPS側input FFTはSysreq開始で別になる。CFはDS FFTをclearしPS overlayを残してlockする。Resetはlock gateで抑止され、続くhost WECで復帰したfields0からsnapshotとDSのalias更新を確認した。READ72はPS cursorをprefixにし、元DS2欄のA/BとCを返す。READ52はpendingだけ変更。SaveはSysreqを解除せずoverlayを保存し、opaque objectはRAM以外へ出していない
- CU outer callerはgeometry変更を先に行うためnormal→alternateでは保存配列copyのAIOOBを起こす（4行）。nativeはD48の限定回復/拒否を使い、これを通常一致目標にしない。通常CU/WECはSysreq復帰後にglobal操作をする

### F104: NetRestore後のPS-only復帰はDetached host formatを残す

- 元2/12欄をRAM自己保存→元画面を22欄DEFへ→Sysreq X→旧2/12欄をNetRestore→Reset/Enter/F1の24行をfresh JVM2回、host GDS/directで確認。Reset/F1後PSは22欄、DSは2/12欄のままなのでREAD72は7spaces。Enterは復元済current PS先頭欄のABをflag4送信し、PS復帰後DSも22欄へ同期するのでREAD72はDEF
- CFはDetachedの時PS22欄を残し、Currentの時PS22欄も消す。DS=PSの自動同期をWTD完了やResetへ追加してはならない。DS代入箇所はCU1437/WEC1519/Sysreq sender2602・2626/NetRestore2850、CFはnull時初期化だけ。Sourceの参照関係をnative一意ownerと借用viewへ変換する（D47）
- SOHはDS表をclearしてcursorMove/resequenceを設定、SFはPS表へ追加、WCC1 reset/eraseはPS表を使う。WCC2 caretはPS表、scope外ENPTUIだけDS表を参照。根拠はDS1601–1631/1952–1989/2219–2334とPS.addFieldToFFT。current physical＋resolved DS metadataをcount/emit双方へ渡し、古いsnapshot本文をREADしない

### F105: 異geometry Sysreq復帰の有効subsetとSource情報欠落

- origin geometry2×network geometry2×host-entry2の8行をfresh JVM2回一致確認。Source Resetはcurrent network geometryを維持する。alt→normalではglobal欄3433を戻すがactive1920だけcopyするため、元G(199)がSysreq X(231)へ失われる。normal→altはcopy AIOOB例外となる
- nativeはcurrent geometryを維持しつつsnapshotの実physicalを復帰し、新しく訪問したsnapshot外tailは現在値を保持する（D48）。inactive Gを保持するのは情報欠落を模倣しない明示例外で、Source完全一致へ混ぜない。正常な同geometryのHost/Textと既存F26のUnicode role欠落例外も区別する

### F106: Sysreq senderは送信時点のPS先頭欄のraw Hostを使う

- rootがDS.sendAid2600–2630、FFT.firstInputField229、Field.getFieldContents333/getLength293を現物直読。senderはPS現在表へ同期し、firstResequence=0の対応範囲ではtable先頭欄（bypass除外なし）の宣言Host配列を取る。getLengthはnonzero maxReturn指定があればそれ、既定は宣言len。末尾Nullだけtrim、内部Nullは40、spaceはtrimしない。Unicode再符号化/field READ formatterや古いmessage-row IDを使わない
- flag1=4/flag2=0/op0、送信後にSysreq snapshot subsetを戻しDSをPSへ再同期、PS endOfRecordだけ実行しDS WCC/EORを勝手に追加しない。current pendingREAD/Aidはtype3復帰で保持。maxReturnが配列より大きい等のSource array例外はnative ReplyCapacity/atomic rollbackで防ぎ、Sourceの200byte仮bufferを製品の隠れた上限へしない
- 私有row1 default/DS IC/MC/PF/message-row/read-imm/opcode/hint/NLS runtimeはSource Save5250の保存fieldに無くlive保持。FFTのnavigation/cursorMoveは表ownerへ付随する。dirtyはnative派生metadataとして復帰prefixと保持tailの実データへ整合させる。非表示は既存ScreenのnonDisplay規則、probeだけが全宣言欄をmaskする区別を現物確認した
- 新規観測はF102 2＋F103 152＋F104 24＋F105 8＝186行。旧F26の12行は別で、全てSource観測件数でありnative pass数ではない。実機・速度・GUIの合格ではない


### F107: Sysreq欄の最後colも通常SFと同じ20終端marker

- authorから未観測境界を照会され、rootがPS.addFieldToFFT3595–3615を直読。start+getDisplayLengthがinside/empty/notborderなら20属性を書き、Sysreqのblank rowでは最後colがそれに当たる
- normal/alternate×37/939×message row1/2/last×keyDown/direct helperの24行をfresh JVM2回で一致。先頭Host34/FieldPlane192、末尾Host20/FieldPlane224、間の欄slotsはNull。row1も同じで、row1col0 defaultのcolor2/attrcolor0/ext8は変わらない。原典事実はSourceのneutral grid条件に限定する
- 値は`display-sysreq-boundary.json`単一所有、条件/hashは`t9-boundary-observations.json`。T9新規Source観測は186＋24＝210行、旧roundtrip12とnative pass件数へ加算しない


### F108: native saveの欄ownerはPS current、DS host formatではない

- authorの照会を受けrootがSave5250Net.saveInformation85–104とDS.processSaveScreen2752ffを再読。SaveFFT/cursor/home/insertはPS current、pendingRead/Aid/PF/msgrow/ICはDS、lockはDS unlock_pendingならfalseというsubset。error_modeだけ解除しSysreq自体は保存/解除しない
- normal/alternate×active Sysreq/Detached/Current×GDS/directの12行をfresh JVM2回一致確認。RAM自己save→CU→restoreで、activeはoverlay1欄、DetachedはPS22欄、Currentは元2欄が戻り、全てsysreq modeはfalse。DS表をencodeする案を否定する実測で、native v2 encodeのPS currentを維持する
- 値は`display-sysreq-save-owner.json`、条件/hashは`t9-save-owner-observations.json`。~~当fixture mode1でsave前true→restorefalse~~というrootの初期説明は値の確認で撤回した。F108 mode1はXをseedしていないためfalse→falseである。D9の保存Master保持は別契約として検証し、この12行に存在しない差を加算しない。opaque objectを永続化していない。T9新規Sourceは210＋12＝222行、旧roundtrip12とnative試験数は別


### F109: 標準130文字overwriteは完走し、insertは最終slotで18拒否

- native初回で130文字の待機契約が失敗したため、rootがACS alternate27×132/37のoverwrite・insert×GDS/direct WTD workerの4連続caseをfresh JVM2回で取得、130step/各caseが完全一致した。workerはSysreq activeで待ち、mainが130個のAを入力してEnter、最大2秒の待機/joinを検査した。通信・速度測定はしていない
- overwriteは130stepすべて受理し、最後cursor3433へwrap、Sysreqを維持してEnterでflag4/body130bytes（EOR込み142bytes）。insertはposition129でoperator18/processedfalseとなりSysreqを戻し、Help trueなので後のEnterを抑止する。既存native insert拒否をSourceでも正しいとする判断はこの実測後に確定した
- 値は`display-sysreq-full-input.json`、条件/hashは`t9-full-input-observations.json`。4case/520stepsであって520 native passではない。T9の新規は単発222行＋4連続case、旧roundtrip12は別計数。既定Working4MiBの不足はnativeの実資源テストで別途確定する

## F110（T10）: ACS actual/replayと両OS native入力を実機2接続でRAM比較

root所有のgate付きproxyで、匿名24x80/FFT2/NVTfalseの実接続を2回取得。各回startup73byte/opcode0とdisplay883byte/opcode3を未接続ACS、Linux/Windows compiled display_probeへRAM適用した。転送gateを同じlock下で閉じてGOを返してから、最初の非bypass欄へMoveTo・canary X・Enterを操作。実ACSのCanary HostPlane/欄MDTを確認し、未接続ACS replayの全logical返信とactual遮断返信が一致。両nativeはgeometry/field数、非blank unmasked host内容、入力前後の全欄mask公開scalar digest、全logical返信digest、最終cursorが実ACSと一致した。Source側DBCS/UnicodeのOne範囲/非mask control無しを別検査し、このSBCS/One画面の比較へ限定する

両回pre-gate転送122byte、post-gate19byte/1replyを遮断。全upstream送信callの計測でgate後転送0。送信call数6/8はTCP分割差で別protocol件数ではない。native probeはPATHにNodeを置かず実行。env loaderだけはscratchの参照測定用で製品/通常試験から呼ばない。Sourceセッション/source reply/temp bytes/digestはRAM pipe以外へ保存せず、t10-live-comparison.jsonは構造metadataと一致boolだけ。ホスト受理/サインオン/Session/TLS/実UI/IMEの合格ではない。F18のnative未実装という当時の境界をこの限定local入力比較で更新する

## F111（T10 cross）: WCC1はactive外へ残ったglobal欄の実planeも処理する

rootはPS5250.resetMDTFields/clearNonbypassFields/eraseField_WorkとDS5250.processWCC1を再直読し、WCC消費側がglobal FFTのstart/endを実planeへ用いると確認。alt snapshot→normal NetRestore→Reset（F105のSource inactive情報欠落でtail GがXになる）へWCC1 group1..7を加えた14行を、GDS/direct2入口・freshJVM2回一致で測定した。geometry24x80のまま実HostPlane3564を持ち、例外0。未modified欄はgroup5/7だけtailをNullへ消し、他groupはX231を保つ。nativeはD48でG199を保持するので、非消去時の値差を通常parityへ混ぜない。これは実機/host受理/GUI測定ではない。numeric ownerはdisplay-inactive-wcc.json、hash/条件はt10-inactive-wcc-observations.json

F110最終source再確認: D51修正後に両OS再buildし、追加2接続でも同じ比較が全一致。最終2runは各pre122/post遮断19byte1reply/gate後転送0、送信call6/6。初回2runの6/8と混同せず、t10-live-before-cross-comparison.jsonを履歴として分離、正式最終評価はt10-live-comparison.jsonの2runを使う。双方ともpayload/画面/返信/digestはRAMのみ

## F112: EraseInputもinactive global modified欄の実physical ownerを処理する
formal review R1の消費側漏れを契機にrootがPS5250::processEraseInput/clearNonbypassFields/eraseField_Workを原典で直読した。EraseInputは全global modified欄を列挙し、nonbypass等の対象だけを消去する。Only/activeEitherは端の予約slotを保持し、実planeとMDTを更新する。active geometryで欄を選別していない。

own scratch T11InactiveEraseFactsを2fresh JVMで実行し、Only/Pure/Either/Open×keyDown63738/直接processEraseInputの各8行がbyte一致、いずれもrows24/physical3564でEraseInput例外無し。数値安全receiptはt11-source-observations.json。SourceのSysreq復帰によるinactive先頭Xへの損失はD48の既知差であり、Native通常payload parityにはしない。既存構造/whole-glyph情報保持の固定拒否を弱めず、global消去が実ownerを扱う根拠とする。

NativeはCCSID939/Only Unicode modified欄のpublic GDS→Sysreq→normal保存復元→Reset→EraseInputでdbcs.rs801 active1920/index3433のpanicを再現した。最初のCCSID37・誤mode setup assert失敗は正常な測定に含めない。D54/T11で全global消去の読取/span/適用/MDTを同期する。
