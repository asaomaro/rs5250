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
- F5: DS5250.sendAllのall-field側はkind0x06/0x42/0x72、masterMDTがtrueのときだけFFT列挙を開始する。modified側は0x07/0x09/0x52/0x82/0x83、欄ごとのMDTを列挙しSBAを挿入する。Null/末尾Null/符号付き/Unicodeと即時latchの分岐が異なる。根拠: DS5250.java sendAll:2372–2578（直読済み）。詳細matrixの数値確認は未完了
- F6: DS5250.sendAidはpending_read=0の一部AIDをpending_aidとして保持し、Help/Sysreq/Attention等を別header経路に分け、SOH-PF/一部AIDはpendingREAD時にcursor/AIDだけ送る。通常入力応答後にpending_read/readPendingを解除する。根拠: DS5250.java sendAid:2580–2738。hiaid/lockedと個別経路の数値測定は継続中
- F7: source masterMDTは独立したPS状態。setMDTがtrueにし、SFはstart0特例を除くmodified欄でtrueにする。resetMDTFieldsは空table時に触らず、非空時は一度falseにして残るmodified欄でtrueへ戻す。restoreFFTはmodified欄でtrueを設定するが、その関数自体に無条件false代入は無い。根拠: PS5250.java setMDT:3494/addFieldToFFT:3544/resetMDTFields:2460、FFT5250.java setRestoredFFT:364。寿命をFFW集合から毎回推測しない。別経路/境界matrixは未完了
- F8: Field5250.getFieldContentsは宣言長のHostPlane、getFieldContentsByUnicodeは返却長/2等の条件に従ってTextPlaneからunitを列挙し、FFFFを飛ばしwide単位で物理位置を進める。根拠: Field5250.java:309–347。DSはさらにsigned/末尾Null/TD等を適用するため一般Codec.encodeだけを返信規則と見なせない
- F9: READ画面はPS.getBufferのHostPlaneを用い、simple/printで上位byteの扱いが異なる。extendedでは行末Null/NLSを取り除き、NLS命令と行終端FFを含む。根拠: PS5250.getBuffer:3530、DS5250.processReadScreen:2858/processReadScreenEA:2893–2953。grid派生の境界と数値確認は未完了
- F10: MandatoryFillはmodifiedかどうか/現在位置/欄の全Null・全非Nullとsigned末尾除外を扱う。modulusはHostPlane低nibble等の既存static規則がある。根拠: Field5250.checkMandatoryFillField:636/isAllNulls/isFieldFull:648–670/checkModulusField:720–779、PS5250.processAIDCode:564。前workのstatic validationと状態検査の接点は内部索引待ち

## 影響範囲
現物nativeのdatastream private Frame/controls/欄、Screen参照/静的検査、wireのGDS/AID/BytesとEBCDIC owner、予算/継続/保存に跨ぐ。新UI/HTTP/Session/socketは今回完成させない。内部の正確なfile:lineは `internal-anchors.md` へ整理中。

## 実現性 / リスク
入力の返り値だけで受理/拒否を判定しない。NVT初期経路を5250と取り違えず、合成のdispatcherと直接helperの異なるgateを区別する。独立global/欄単位stateを追加する場合、clear/WCC/保存/復元/継続/retained費用を同時に確認する。原典の固定配列長/例外は実測して扱いを決める。現時点でdesign承認に十分な全範囲の観測はまだ揃っていない。

## 実装アンカー
現在のnative索引は内部read-only調査中。一次の探索起点はPS5250.keyDown/processCharKeyStroke/inputChar/insertChar/processDeleteChar/processFieldPlusMinusAndExit/processAIDCode、DS5250.sendAll/sendAid/processReadScreen/processReadScreenEA、Field5250の取得/検査、FFT5250の列挙/必須欄検査。デコンパイル物はrepo外scratchで読み直し、vendorコードやコメントをrepoへ写さない。

## 実装時の注意
秘密を含む本来のwire返信と、秘匿済み公開Screen/診断を分ける。実機payloadや資格情報を通常fixtureへ使わず、合成numericを使う。rootのみ一次/実機/外部を触る。未対応のキー/拡張を空効果の成功stubへ変えない。依存workは完了済みだが入力/READの新APIはまだ存在しない。

## design への申し送り
調査継続中。F3だけで全入力の拒否/atomic性を決めない。全READ/入力matrixと新state寿命、canonical Unicode/DBCS入力、未対応拡張と分割を確定してからdesign/architectureへ進む。


### 追加の接点（調査継続）
- F11: 現nativeのReadRequestはkindのみで最終Screenを後処理しても命令時点の状態を再現できない場合がある。原典もGDS0x06/0x07でsendAllしてからprocessCommand、command0x72/0x83もその地点で送る。根拠: internal-anchors §4、DS5250.tokenizeData:1004–1016/processCommand:1281–1292。返信時点matrixを追加してから責務を決める
- F12: 未秘匿Frameから返却するBytesと公開Screenからのmasked表示は別の所有境界。既存Codec EncodedはDebugでbyteを示すため、新しい入力/返信の診断へ直接deriveしない。根拠: internal-anchors §2/4/5、crates/ebcdic/src/codec.rs::Encoded、tn5250/model.rs::Bytes。具体的な試行/返却APIは未決定
- F13: source reset/clear/restoreのmasterMDTとfieldExitReqFlagは自動に同じ寿命にはならない。SF modifiedの通常startでmaster true/exit required flag true、start0 branchではその設定を通らない。restoreFFTもstart0を別扱いにする。根拠: PS5250.addFieldToFFT:3544–3578、FFT5250.setRestoredFFT:364–388。保存/clear/WCC/空field matrixを追加測定する

- F14: READ ordinary/embedded+trailingNull、signed negative、Unicodeの3variant×8kind×直接sendAll/実dispatcherの2経路＝48行を2独立JVMで確認。24組すべてbody一致。all0x06/0x42/0x72は全欄を連結、ordinary Null→0x40、Unicode Null→U+0020。modified0x07/0x09/0x52/0x82/0x83はSBA＋末尾Null除去。0x09/0x52だけ内部Null→space、signed末尾sign除去とdigit低nibble負overpunch。0x07/0x82/0x83は内部Null/signを保持。modified UnicodeはTD16＋BE16 byte長＋u16BE、all UnicodeにはTD無し。0x72/0x83実commandとGDS0x06/0x07のAIDは0。根拠: `acs-read-reply-observations.json` とF5/F6一次関数。対象外variant/DBCS/最大長/empty/master偽は追加調査する
- F15: 14合成操作列・65stepsを2JVMで一致確認（`acs-input-sequence-observations.json`）。numeric error後の通常文字はhelp gateで抑制、Reset後は再入力可。locked中のResetはerrormode無しでは通らず、Insert toggle等の許可キーは別。mandatory-fillのTabはerror20、mandatory-entry未変更欄＋別欄変更後Enterはerror7、explicit exit欄満杯後追加はerror24、right-adjust未完了Enterはerror32。明示欄完了でright-zeroは[0xF0,0xF0,0xF1,0xF2]、right-blankは[0x40,0x40,0xC1,0xC2]、signed-minusは[0x40,0xF1,0xF2,0x60]。monocaseはa/b→[0xC1,0xC2]、通常欄は[0x81,0x82]。すべてunconnectedのsource操作で、実ホスト受理/実UIの合格ではない。入力/操作の細部をこの14列だけで全面同等とはしない

- F16: 4CCSID（37/273/939/1399）×6mode（none/Only/Pure/Either/Open/Unicode）×6scalar（A/一/全角space/U+2000B/Euro/U+1F600）×dispatcher/直接helper＝288行を2JVMで再現し、144組のhost/text/DBCS/Unicode/cursor/MDT/help/欄と送信が一致した（`acs-character-input-observations.json`）。37/273のnon-Unicodeモードへ補助文字を入れる40行ではsourceがArrayIndexOutOfBoundsException、これは成功目標ではない。最初の検査scriptで「全例外無し」の仮定が失敗したが、観測データ自体は二回一致し、例外を含む目標として分離した
- F17: F16のUnicode欄へU+2000B入力は全4CCSIDでcursor2→4、Text[55360,56331]、Unicode roles[145,146]、つまり**入力では補助scalarを2物理桁**へ置く。受信WDSFの2UTF16 unit→4物理桁とは同一ではない。続くREAD0x42のUnicode返信は先頭unit216,64だけになりlow surrogateを落とす。U+1F600もhigh216,61だけで同じ。2経路/2JVMで一致した原典の情報破棄であり、nativeは同じ破棄を義務としない。根拠: `acs-character-input-observations.json` mode5/scalar131083,128512、PS5250.putSBChar:3334–3437/putDBChar:3439、Field5250.getFieldContentsByUnicode:309。DBCSから復号したfull scalar Two/受信wire unit Fourと既存型の区別を崩さない。nativeの具体的返却長/範囲は追加測定後にdesignで決める

- F18: 匿名実機を2接続し、実際のACSがNVTmode=false/24×80/FFT2であることを確認した（`live-local-input-observations.json`）。入力前にproxyの送信gateをlock下で閉じ、JavaへGOを返してからローカルcanary X/Enterを操作した。pre-gate送信は122byte、post-gateクライアント応答19byteは各回1recordを遮断し、全upstream送信callのmeterでgate後転送0を確認した。各incoming GDS73byte startup/883byte表示を別の**未接続**ACSへRAM再生し同じローカル操作をすると、実接続ACSの遮断した返信と完全一致した。client入力を実ホストへ転送せず、server資産/資格情報/画面/返信/hashを保存しない。Rust入力実装はまだ無いためnative比較は未実施。ホスト側の応答受理やサインオンを確認したとはしない。TCPの送信call数5/6は分割条件で変わり、同じbyte量を別のprotocol件数に読み替えない。F1のcanonical未接続5250経路が、この実画面/局所操作でも妥当な比較経路になることを確認した
