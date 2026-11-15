# 調査: native表示datastream

## 調査の問い
- Q1: 標準command/orderの入力境界、適用順、byte消費/状態/応答は何か
- Q2: PSのhost/text/属性/欄/DBCS/Unicode面へ各orderが何を保存し、既存native modelへどう渡せるか
- Q3: WCC/input待ち/clear/roll/save/restoreの状態寿命と複合commandの効果、ENPTUI等の拡張境界は何か
- Q4: 切断/不正/巨大入力/失敗原子性/秘匿と予算をどう定義できるか
- Q5: 匿名実機で受けた実際の初期表示を、秘密/実画面を保存せず複数経路確認できるか

## 判明した事実
- F1: rootがinstalled jarのDS5250.processCommand/processWriteToDisplay/processClearUnit/processClearFMT/processRoll/processWriteErrorCode/processWCC1/preprocessWCC2/processWCC2/initKeyboardを直読した。commandはESC04の後のIDで分岐し、WTD11はWCC1/2を持つ。WTD中orderは01/02/03/10/11/12/13/14/15/1D、command側は24種のcase値。入力不足/状態の正確な全境界は未確定。源泉はacsbundle内plugins/emulator/acshod2.jar、クラス名com.ibm.eNetwork.ECL.tn5250.DS5250。vendor sourceはscratchのみ
- F2: actual coreの未接続ECLSession/PS/DSにbaseline ClearUnit後の合成20caseを二JVMで渡し、各消費長・固定sense・cursor/SBA・全7plane・fieldとread/WCC内部stateを数値観測。両run完全一致。hash/条件はmeasurement-evidence。正常WTDはSBAを0から開始し、ClearUnitはSBA/cursor1で初期属性を書き込む。read42/52/82はpending_readへそれぞれ値を保持。これはコードページ37の合成値で、完全DS/実機の合格ではない
- F3: 既存CFR sourceのprocessWriteErrorCodeはisWriteErrorCode=true/falseの間のwrite呼出を落とし、extended側にしかwriteが無いように見える。しかしactual coreは通常/extended両caseを消費する。rootがjavap -c -pで当該methodを直読し、bytecode offset275..284に通常のprocessWriteToDisplay呼出と返値格納があることを確認。以降の設計ではdecompile表現を確定事実にせずbytecode/実観測を優先する。プロトコルの不具合とは断定しない
- F4: WCC2は各WTDで前処理してpendingCCbyte2へ集約し、command列末尾に適用される。入力待ちread42/52/82と即時read72/83、screenread62/64/66/68/6A/6Cは別の分岐。initKeyboardはpending_read/aid/readPendをclearする。完全なlock/contention/READ返却規則は未確定

- F5: PS5250.endOfRecordはprocessTranslate（DBCS/Unicode翻訳と属性伝播）を実行する。初回20caseはcommand適用直後の中間phaseだったため、actual endOfRecord後の20caseを二JVM再採取。差分はmeasurement-evidenceのphase比較に残し、公開画面の最終目標にはfinalized側を使う。根拠PS5250.writeString/addChar/processTranslate/propagateAttributeとECLPS.endOfRecordをroot直読

- F6: Telnet.process_EORのbytecodeを直読し、PS.endOfRecord→DataStream.endOfRecordの順を確認。DS5250.endOfRecordはWCC2 unlock_pendingがある場合にPSのlockを解除しpendingをclearする。PSだけのphaseを最終lock結果として扱わず、WCC1全256/WCC2全256/32属性等の572caseを両EOR後に二JVM再採取した。hash/中間phase訂正はmeasurement-evidence。単一命令でなくread前後と複数WTDも観測したが、複合列全体の網羅を主張しない

- F7（実機/Q5）: live RAM proxyで実際のGDS受信を確認し、実ACSのFFT入力欄が出現し接続が維持されるまで待った二runは24×80・FFT入力2欄・HACL表示欄57・入力欄bounds/全1920座標往復が正常。各runでGDS73byte/opcode0/header11と891byte/opcode3/header10（body881）を受信。raw payload/実画面/host識別子/資格情報は保存せず形だけをevidenceへ残した。ESC隣接6は単純byte数えでcommand parserの結果ではない。自動signon/host入力/host object操作は無し
- F8（過去観測の訂正）: 前work F13の待ち条件HACL表示欄count>0はlocal既定bufferの1欄でも成立し、今回の短待ち試行では実際の受信GDS0だった。したがって以前のfield1/24×80を「host初期画面に到達」の証拠として使わない。HACL表示欄とFFT入力欄も区別する。新しいF7は受信GDSと実FFTを合わせて確かめた。旧research/evidence/公開手順とdecisionを同期し、過去の数値自体は履歴として残す

- F9: DS5250.processSaveScreen/RestoreScreen/readNetSavedScreenとSave5250Net.saveInformation/writeNetSavedScreen/restoreNetNulls/restoreNetPlanesをroot直読。ACSの保存積荷はJava serializationをdeflateしたもので、host/文字/NLS/DBCS/Unicode/FFT/進行・pending read/aid/lock/cursor等を含む。これはwireの標準文字列ではない。RustでACSのserializationを読み書きすべきとは未確定で、新規製品の保存形式とhost側の返却契約を設計前に分ける。ACSのinflateにはサイズを増やすwhileがあり、任意の壊れた圧縮列を実コアへfuzzしない。正常な自身の保存/復元のみ測る。nativeは入力/展開/保持を必ず有界にする
- 記録訂正の内部レビュー: 別コンテキストがD2/F7/F8と過去research/evidence/検証/公開文書の同期を点検しCHECK ok/FINDINGS0。一次資料/host照合はrootのみ、coding taskcheckの件数には入れない

- F10: 自身が生成した正常なfull/partial保存を実ACSへ戻す4case（各tail READ52無し/有り）を二JVMで実行し数値一致。private保存積荷は出力せず、前後7plane/stateのRLEだけを保存。full保存では末尾READ52を足してもpendingReadは保存時42のまま、partial保存では末尾READ52が適用され82になる。fullの積荷が残りrecord全部として消費される経路と、partialの明示lengthの差を区別する。TextPlaneはfullで最終行80桁、partialで5桁がNUL→spaceとなる差を観測したがHostPlane等は同じ。これをhost側の積荷契約や全restore経路へ一般化しない

- F11: DS.processWSFOrderとENPTUI5250.processWSFOrder/processWriteData/processCCSIDbasedWriteDataをroot直読。WDSF15のmajor length/ID D9/subtype54のflags40はCCSID13488/17584/1200のBE16 unit列をPS.writeStringByUnicodeへ渡す。GUI構築と同じextension classにあり、Unicode表示だけでもこの経路が要る。flags80の既存欄データ/continued分割やGUI/window/grid全体の境界はまだ未確定
- F12: CCSID37/939/1399のSOSI/欄DBCS4種/WEA/Unicode等60caseを二JVMで測定。Unicode u caseは明示property有効、全plane/DS flags/消費/stateを数値保存。3件のplane末尾DBCS越境はACS ArrayIndexOutOfBoundsでありnative成功へ数えない。normal文字とrow跨ぎ/最後のplane端を分ける
- F13: 補助文字U+2000BをUnicode WDSFで受けるとTextPlaneはhigh×2/low×2、DBCS flagsはlead/trail×2、SBAが4進み、その後Aは4起点に置かれる。別経路のpublic PS.writeStringByUnicode([high,low])でもCCSID37/939/1399すべてSBA4→A後5を別JVM二回確認した。単一scalarでも物理span4を保持する必要があり、既存Columnsの1/2限定は十分でない。Rustで孤立surrogateや旧JS sentinelをpublic charへ持ち込む解決はしない。現modelのままASCIIspace等を足して幅を偽装しない

- F14: FFT5250.addFieldToFFT/checkNewFieldとField5250.setFFW/checkFieldLengthをroot直読し、既存欄更新5caseを二JVM測定。SFの同一位置は旧欄FFWだけを更新し旧長を保持、既存欄より前の位置でも後方の既存欄を再利用する経路がある。長さ1の既存欄をsigned FFw4700へ更新してもsense0・start=end82で残る。新規欄の長さ検査と、保持済み状態の構造不変条件は同一ではない。先の原典checkFieldLength真理表は新規作成判定として維持し、全状態がその規則を常に満たすとは言わない。future progress255もsense0で受理する。oldmodelの強いcreation/global-target制約を、正常な段階更新の投影へそのまま適用しない

- F15: PS5250.resetMDTFields/clearNonbypassFields/eraseField_WorkとField5250.setMDT/resetMDTをroot直読。MDTは0800で、先の572matrixのFFW4008/6000はMDT無しだったため、それをmodified欄の検証と呼ばない。別にFFW4800/6800（入力/バイパス両方MDT有り）のWCC1全256を二JVMで採取した。新旧状態の両matrixでreset/eraseの条件差を評価する

- F16: WEC後のpublic clearErrorModeをread42/52/82×IC有無の6caseで二JVM測定。エラー行1840→ack後-1、pending_readは42の場合だけ元66へ戻り、52/82は0のまま。WECにICがあればcursor1849がack後も保持される。PS.clearErrorMode/restoreMsgLinePosition/restoreScreenInfoをroot直読した
- F17: WEC後に次WTDをowned workerで実行すると実際にWAITINGとなり、main側のclearErrorMode後に完了（5byte消費）する経路を二JVM確認。DS.checkContentionのwhile/waitと対応する。pure native APIを無限waitにせず、メッセージack待ちを明示する状態/結果が必要。CaptureをPS.aDS/sessionへ明示bindし直し、以前の572/60/5/256 caseの共通数値が変わらないことも全再測定で確認した

- F18: PS_SIZE2/5の実session-owned DS（Capture置換無し）で初期/alternate/alternate/clearを二JVM測定。model5も初期24×80、alternateは27×132、ClearUnitで24×80へ戻る。model2は常に24×80。DS constructorは元model/sizeをaltへ保存してからnormalサイズへするので、通常のCapture再構築はalt専用観測には使わない。PS.GetDSの実instanceで確認した

- F19: save数値観測をSBA/home/insert/cursor-visible/read-latch/last-CC/MC/SOHへ拡張して同じ4caseを二JVMで確認。full restoreのSBAは86→0、partialは86→91であり、元write addressをそのまま復元しない。Source Save5250Netはcursor/home/insert/lock/pending read/aid/geometry/SOH/IC/FFT/planesを保存する一方、currentSBA/MC/last-read-CC/read_imm/msgWaitingなどは保存対象に無い。native保存の対象をRuntimeControls丸ごとコピーとして定義しない

- F20: rootがCodePage.IsDBCSCharの実overloadを直読。PS呼出しはwidth=trueでwtwidth経路を使うが、SBCS+非null FontMetricsのGUI時は実glyph幅を比べる経路もある。headlessのfm=nullでPS.writeStringByUnicodeを全65536unit×CCSID37/939/1399、同じPS引数を使うIsDBCSCharとの別経路比較を二JVMで実施し差0、wideRangesは3CCSIDで同一。数値表をacs-unicode-width-observationsに保存。nativeのcanonical幅はこのnumeric kernelを用い、Rust一般Unicode幅へ置き換えない。SBCS GUIの任意FontMetrics時の配置同等は未確認として後続UIへ残す。surrogateはprivate wire unitとして測り、意味scalarへまとめる際にunit幅を加算する

- F21: rootが未接続の実session-owned PSをCCSID37/939/1399で構築し、CU前後を二JVMで比較（acs-initial-observations、6case一致）。初期のhost/text/field/Unicode/DBCS面は全Null、cursor/SBA0、欄0、keyboard unlocked。CU後は先頭host/text32・field224、cursor/SBA1、lockedとなる。ECLPS constructorのcursor/lock初期化とcreatePlanesのzero配列生成bytecodeも確認。constructorをCUで代用しない。初期ColorPlane0はhost属性値ではなく、native既定属性20の初期表示色同等性は主張しない

- F22: rootがSave→restoreの自己生成積荷だけをRAM保持し、同record WTD+full/partial Saveと、GDS opcode4のbody2/4/6byteを二JVMで比較（acs-save-prelude-observations、8case一致）。WTD unlock+full Saveはrecord終了後unlockedでもrestoreするとlocked、partialはrestore後もunlocked。DS.processCommandのpartialだけpending WCC2確定→SaveとSave5250Netのlock保存条件に対応する。opcode4のbody040204520008では後続READ52を適用せずpending66を保ち、command直呼出しでは82へ変わる。body04020000の4byteゼロpaddingもSave応答1を出す。GDS token return0は消費byte数の主張に使わない。送信payload/Java objectは記録しない

- F23: T4のWTDをCU未実装のconstructorへ正しく適用するため、rootが自身のDisplayFacts harnessから初期CUだけを除き、既存572matrix/5field入力を二JVMずつ再測定した（acs-initial-command-observations/acs-initial-field-observations、全一致）。最初のmatrix runは別repo Cargo試験と重なったため採用せず、終了後の二runへ取り直した。時間/RSSの主張は無い。数値は未受信allNullから始める条件で、CU基準の既存数値と混ぜない

- F24: rootがDS.processWriteToDisplay、PS.writeExtAttribute/eraseToAddress/addFieldToFFT/addChar、FFT.checkNewField、Field5250 constructor/getCCSID/getMaxReturnDataLengthを再直読してoperandを確定した。SOHは01/L/payload L、L1..7。payload0のcursorMoveInput10はglobal FCWprogressと別、payload2はL>2でresequence、payload3はL>3でmessage row、payload4..6はL>4でPF mask3byte（F1..8/F9..16/F17..24、80から01）。sourceのL5/6読越しは安全なRust処理へ持ち込まない。RAは02/row/col/valueのinclusive target、逆行拒否。EAは03/row/col/L/selectors(L-1)、L2..5、00/FFが表示消去、05がDBCS NLS消去。各selector後SBAはtarget+1で、次selectorも同じtargetを使う。WEA12/type/valueはtype05のDBCS NLSだけ（81 begin、80 end、00 clear）、位置を進めない
- F25: SFはFFW先頭>=40のとき2byte FFWと先頭>=80の2byte FCW列を読む。その後attr20..3F/lengthBE16。82のlow00/20/40/80はDBCS Only/Pure/Either/Open、SBCSではsourceは無視。88low0はSequential・非zeroはTo、90/91がCCSIDのhigh/low、92/93がmax-return high/low、結合0は未指定。B140/B1A0がmod11/mod10。exact start reuseだけFFW更新、定義順の後方欄へreuseする経路はFFWも更新しない（F14の広い「FFWだけ更新」はこの区別へ限定する）。いずれも旧len/FCWを保持。incoming attrは現在SBAのphysical planeへ書き、旧metadataへ無条件に移さない。通常attributeはField5250が所有しないためnative FieldSpec.attributeは実欄startのcurrent effective属性へ同期する。PSは旧displaylenの終端へdefault attrを補う一方、DSの連続SF用次attr位置は宣言した新lenを使う

- F26: OrderBoundaryFactsの21合成入力を初期allNullから二JVM測定（acs-order-boundary-observations、全一致）。SOH L5/6は後続文字をPF maskへ読んでしまう一方、L1..4/7と7byte PF指定は有限な契約へ切れる。SBA1,0の通常文字/単独末尾はACS配列例外、直後SFはfield start0で成功。EA00/FFは成功、01/02/05（SBCS）はsense268763437、複数selector00/FFは二つ目が逆行sense268763427。exact SFのhidden→visibleとbefore-existing SF、start0欄の後でcell0marker20/27を上書きする経路も記録。field start0をrow1defaultだけで固定せずcurrent physical cell0へ同期する
- F27: rootがDS.initKeyboard/preprocessWCC2とPS.setDefaultInsertCursor/setInsertCursorを直読。ICはMCを消しIC/homeを保存し、normalでは即cursorを動かさない。MCも保存だけで、WTD末尾のWCC2前処理が適用する。zero WCCでも、lockedまたは当該recordのkbd_state_chgでdefault moveが有効になる。initKeyboardはlock/resetInsert/pending read/aid/unlockの制御を更新するがcursorを直接動かさない。default moveではIC無しなら定義順の最初の非bypass欄start（無ければ0）をhome/cursorにし、ICがあればICを使い、MCが最後に優先する。移動抑止でもMC指定は適用する。WTD_IC/MCはrecord開始時に一律resetしない。T4のzero-WCCもこの実際の依存部分を含み、非zero WCCはT5へ残す

- F28: rootがPS.addCharの先頭host07→20処理を見つけ、TDの00..1Fとliteral/TD07の位置差36caseを二JVMで測った（acs-control-byte-observations、全一致）。SBCS表示は00..1Bと1Dがspace、例外07がDEL、1Cが*、1Eが;、1FがU2588。SO/SIはSBCSで物理rawはliteralのままだが表示glyph U000E/U000Fではない。T3の「codecのcharをそのまま表示できる」という実装/試験上の前提をこの実測で破棄する。nativeはrawを保持し、display固有mappingを使う。先頭07はACSがHostPlaneを20に捨てる一方TextPlaneはDELを保ち、他位置はHost07/TextDEL。この限定情報破棄だけはD13の例外とする
- F29: rootがPS.writeString/addCharとEAを直読し、最終plane桁のdata/TD/RA/EAを9case・二JVMで確認（acs-plane-end-observations、全一致）。通常data/TDの1runが最終桁ちょうどならSBA0へmodulo、同じrunが越えるとACS配列例外となる。data A→IC order→data Bの別runはwrap後に成功する。RAはinclusive targetまでなので最終桁後SBA0、後続dataも成功。EAは最終target+1=1920を保持し後続dataはACS例外。nativeは越境run/EA後writeを有界なInvalidAddressでatomic拒否し、同run途中のwrapを捏造しない

- F30: rootがCodePage.sb2uni/fakeDisplaySBCharをbytecodeで直読。display補正はraw byteだけでなくdecoded scalarへ掛かる。既定でSO/SI→space、U001F→U2588、NBSP/UFFFD→space、残りC0/C1→space、DELは保持し、PSのraw1C/1E例外が別にある。これをPS.writeStringの全256byte×7要求CCSIDと独立sb2uni経路で二JVM比較した（acs-display-byte-observations）。属性20..3FはPSがattributeとして処理するのでchar変換と混同しない。37/273/930/939/1399を通常目標へ使う。290はACSがDBCSsession trueで、native codecのpure SBCS扱いと表示modeを同一視できないためT6で確認する。1027要求はvendor converter警告があり、数値を同等性の正典にしない。初回は警告stdoutがJSONへ混ざったため採用せず、観測器自身のPrintStreamを分離して二run取り直した。custom translation table/IsSOSIDisplayオプションは今回の既定経路に含まない

- F31: F30の全byte比較でmixed930/939/1399は先頭07のTextもspaceになると判明した（37/273はDEL、独立CodePage07は全5CCSIDでDEL）。rootがPS.processTranslate/translatePlaneを直読し、mixedは書換済みHost20を再翻訳する経路と確認。D13の「DEL表示はACSに一致」という主張を37/273へ限定し、mixed3はraw07と意味DELの両方を捨てるACSへの限定情報保持例外とする。その他byte/位置へ例外を広げない

## 影響範囲
既存wire ownedイベントとscreen private model/field/limits、ebcdicのraw codec。実物の内部アンカーは別担当が調査中。元Node API/JSON形は維持対象ではない

## 実現性 / リスク
型1/2桁上限と欄作成条件を見直す必要がある（D3/D4）。標準表示、Unicode text subset、native自身の保存/復元と応答要求の保持に範囲を閉じ、未対応extensionは具体的な型で拒否する方針をdesignで選ぶ。旧Java serialization/旧Node保存形式のreaderを作る根拠は無い。hostがnative保存積荷を返す実相互運用はSession/実操作が出来てから確認する対象で、このworkのACS自己保存測定をhost仕様の証明へ広げない
CFRが呼出そのものを欠落させる実例が見つかったため、非自明な経路はbytecodeと実コア観測を重ねる。画面に未知値を空白/既定へ埋めない。切断時のACS例外を安全なRust失敗へ写す方針と、正常命令の意味を混同しない

## 実装アンカー
既存Rustは[internal-anchors.md](internal-anchors.md)にF1–F8として索引化。新規command適用/save状態/専用error/予算の追加箇所はdesignで確定するまで未特定とする

## 実装時の注意
外部/ACS/実機はroot専管。秘密envを読まず、実画面/資格情報を追跡へ持ち帰らない。合成測定は未接続placeholderで、sendはcapture subclassで遮断。通常試験へJava/ACS依存を持ち込まない

## design への申し送り
Q1–Q5の設計に必要な標準表示境界・物理4桁・作成/保持metadataの差・WCC/read/error待ち・初期実受信と内部Rust接点をF1–F18/数値資料へ固定した。次の未確認は対象外/後続境界として設計へ明示する。
- 完全ENPTUI GUI/window/選択/スクロールバー/罫線/HTML DDS/マウス、複雑なwordwrap/continued編集は後続T10。未対応を無視して成功にせず、対応feature表をdesignへ置く
- READ応答の全byte生成/入力操作の完了、socket/TLS/認証/Sessionは後続。今回の応答要求/入力待ち型を完成した送信と呼ばない
- ACS/旧Nodeのopaque保存形式との互換は作らない。新native保存の相互運用と実操作のhost echoはSession検証へ引継ぎ、通常試験ではnative自身のbounded保存/復元と既存ACSのstate効果を比較する
- 実機はGDS実受信とFFT/geometryに限る。新native適用後の同一受信の比較は実装後にRAM経由で行い、画面payloadをfixtureへ保存しない

物理byte/UTF16 unit/Unicode scalar/UTF8 byte/物理spanを別に扱う。公的/保存用のJS互換unit配列を作らず、不可欠なwire UTF16はprivateな型として保持する。新private stateはwire更新に必要なraw/overlayと派生公開画面の責務を分け、単なる旧plane公開を移植しない。予算は命令/展開/保存/応答と画面費用を共有した上限内で検査し、atomicな更新を設計する
