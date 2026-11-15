# 調査: native画面・欄・参照/入力検証

## 調査の問い
Q1: 旧TS型を前提にせず、画面/文字/物理桁/欄/属性にどの情報が必要か。
Q2: 位置/検索/欄移動とDBCSのACS実挙動は何か。
Q3: 文字種/署名数字/保護/IO/DBCS/検算は同じ判定か。
Q4: 秘密と不整合/費用の境界、現在のRustへの接点は何か。

## 判明した事実
- F1（Q1/Q4）: 現在のTNにはscreen module/consumerは無い。wire eventはowned byteで、GDS parserはpayloadをborrowするだけ。Codecはwireのraw unit、保存はString、画面情報へSCS型を再輸出する必要は無い。根拠internal-anchors F1–F6の実Rust symbol/行。新modelへ旧snapshotを受理させるcallerは無い
- F2（Q1）: rootは実ACS jarのPS5250/Field5250/FFT5250/ECLPS/ColorRemapModel5250/ScreenTextをscratchで直読した。Field5250 constructorは属性位置の次をstartとし、表示長・FFW・DBCS4種・continued/resequence/progress/UnicodeCCSID/最大返却byte等を別に持つ。raw hostとtextを分け、Unicode欄の返却長と表示長も別。根拠Field5250 constructor(:122), getDisplayLength/getFieldContents/isUnicodeField/getCCSID(:303/:334/:962)
- F3（Q1/Q2）: ECLPS位置APIは1起点、内部planes/FFTは0起点。範囲外はerror、算術はrow=(pos-1)/cols+1等。IsDBCSChar/2ndはDBCSPlaneのC0/80、IsSO/SIはHostPlaneの14/15を読む。PS5250.putDBCharは隣接2物理桁を使い、表示charのUnicode幅だけで判定しない。根拠ECLPS ConvertPos/RowCol(:2643–2700), IsDBCS*:3790–3842、PS putDBChar/putSO/putSI(:3439–3476)
- F4（Q1）: PS5250.setAttributeToPlanes(20..3F)のColorAttributesPlaneは7色category、Exfieldは表示08/反転80/下線20/点滅40/列区切り10。列区切りは30..37/3Fの9値。非表示27/2F/37/3Fでは08を落とし、2F/37/3Fの色はgreenへ潰す。ColorRemapModel5250 FIELD_*定数0..6はgreen/white/red/turquoise/yellow/pink/blue。原典PS:1917–2165、ColorRemapModel5250:定数/constructor。ScreenFacts別JVM2runで全32属性の実planeを確認。数値はacs-numeric-observations.json
- F5（Q1）: ScreenTextはCS各桁の右端と、条件により前桁との境界へ点/線を描く。line/dotと表示/印刷設定は別。根拠ScreenText scratch:2735–2781。実paint pixelは本workで測っておらず、native helperでpixel完全一致は主張しない
- F6（Q2）: FFTのnext/previousは定義順・bypass・continued先頭・cursor progress・standard field listを参照し、SO開始はopen以外で+1。standard listはscrollbar/continued中間末尾を除く。checkNewFieldは後からの同startを更新し、順序外の新定義を通常addしない。故意にVector直接reverseすると通常wire適用とは異なる。root再読FFT:146–230/:531–593。NavigationFactsは8layout×1920位置の2方向を2JVM再実行し一致。全layoutをhostが生成することは未確認
- F6b（Q2/T4補足）: Field5250のFCW8800は数値0でも進行欄flagを立て、FFT cursorProgressOnを有効にする。ZeroProgressFacts二JVMで、continued中間start49の逆進がascendingではflag無効29/有効9、reverseでは無効9/有効89と変わった。source Field constructorのcase8800、FFT previous/getStandardFieldListが根拠。ShiftFftFactsも別経路で全4種×1920位置を二run測り、PS dispatcherとの差8位置（各modeのposition0/10）を分離した。D7で旧Option progressをnative enumへ訂正する
- F6c（Q2/T4補足）: 実addFieldToFFT(8800)→clearFFT→進行指定無し4欄（9通常/29first/109middle/189last）の追加後、cursorProgressOnはtrueのまま、進行欄無しでもprevious(108)=9。flagを直接変更せず別JVM2回で確認。ClearProgressFactsの生数値が根拠。global状態を欄から導出せずD8でnative modelへ独立保持する。これは合成FFT componentの実メソッド経路で、hostがそのsequenceを出す条件の一般化ではない
- F7（Q2）: PSのTab/BacktabはFFT照会に加えてmandatory/exit flag/selection等を更新する。DBCS Backtabは直前SOを見て戻す。4種×1920位置の実process*Ex二runは一致し、position0のBacktabにはrange例外がある。これは合成DBCS状態のcomponent観測で、完全dispatcher/実キーの例外扱いではない。根拠PS:3811–3834/:3937–3965、ShiftNavigationFacts-finalの二run。型付きnative APIの安全な境界はdesignで定める
- F8（Q2）: ECLPS SearchText/searchPlaneはtextのNULとDBCS時のSO/SIをspaceにし、forward/backwardで線形検索する。SearchStringはDBCS文字をphysical plane向けに展開する別入口。SearchPlane自体はnonDisplay属性を検査しない。根拠ECLPS:1355–1402/:1592–1640。SearchFacts最終二runの48caseで方向/跨行/不存在、SO/SI二caseと座標4点を確認。最初はshadowされたPS側だけのDBCS flagを変更して誤ったsetupだったため、最終はECLPS側も設定して再測定した。Unicode casefoldやDBCS補助文字検索の完全ACS挙動は未確認
- F9（Q3）: Field5250のalphaはJava char upper/lowerとspace/comma/minus/dot、numericはdigitとspace/comma/minus/dot/plus、digitsはdigitとNUL。実全65536 charの許容数2812/375/371。別経路のPS.checkSBCSFieldでも3mode各65536を呼び、直接Field判定との差0を2JVMで確認。原典Field:676–702、PS:3273–3308、ScreenFacts/InputFactsの数値
- F10（Q3）: signed-numericはnumeric-onlyと同じ文字集合ではない。PSでは通常数字/NULのみ、最終符号桁は既定NULのみ、明示sign入力許可時はspace/minus/NUL。protectedとIOのkeyboard拒否も文字種とは別。72signed case＋3gate caseを二run観測（InputFacts）。根拠PS:3273–3333。旧TSのtrim/current文字免除をACSの同判定と呼ぶ根拠は無い。complete keyboard/貼付/編集状態の検証は後続
- F11（Q3）: Field5250 checkModulusFieldはhost planeの欄範囲とsignedの末尾除外を使い、下位nibbleを法10/11で検算する。9超のnibbleは0、全nibbleが0なら通す。JS trimしたStringがkernelではない。1400合成raw unit（2法×700）を再実行し二JVM一致。根拠Field:720–791、ScreenFacts.self_check。新native仕様で何を検算するかはdesignへ
- F12（Q1/Q3）: DBCS only/either表示長は4以上偶数、pureは2以上偶数、signed長1不可、自己検算33以下の制限はNone/Openで、Only/Pure/EitherのDBCS長条件が先に適用される（T2で270組合せの実ACS別JVM二runを追加しD5で訂正）、continued/wrap/進行には追加条件がある。only/pureはSBCSを許さず、eitherは現在modeと入力位置で切替えも行う。根拠Field checkFieldLength/checkFieldValidity(:255–278/:794–828)、PS checkDBCSField(:3228–3270)。本sliceの静的検証と完全編集状態を区別する必要がある
- F13（実機/Q1）: 秘密は--env-fileで実行プロセスへ渡すだけとし、ACSへはhostだけを環境で渡した。ECLSession.SESSION_SSO_ENABLED_DEFAULT=falseもactual javap -constantsで確認した。~~実ACSでanonymous接続を別JVM2回、初めてfieldが見えた画面は24×80・field1・全field範囲内・全1920座標の往復一致。~~ 訂正（20261115-native-display-datastream D2/F7/F8）: これは接続直後のACS buffer観測で、GDS受信を確認しておらずhost初期表示の証拠にはしない。数値は履歴として維持する。ログイン/キー入力/host object操作は無し。本文/識別子は保存せず、匿名数値だけmeasurement-evidence.jsonへ保存。初期metadataであり、signon/menu表示や全host書式を確認したとはしない

## 影響範囲
新規 `crates/tn5250/src/screen/` とpublic入口、直接native tests/examples（必要ならbounded probe）、docs/親T10。base/ebcdicの型/通信WireLimitsとserver webのAPIは変更せず利用する候補。内部アンカー文書に現consumerと単位/診断上の制約を示す。

## 実現性 / リスク
意味文字と物理桁・生byteを型で分けられるが、hidden公開/検索、DBCSの継続桁、入力文字種と完全editing stateの混同が主なリスク。ACSが情報を捨てる色、Java char分類のUnicode版、signed/continued/progressと無効な直接Vector合成の例外を、旧API再現のために一律正常化してはならない。原典の表現は写さず数値/手順という事実だけから書く。

## 実装アンカー
- A1: `tn5250/src/lib.rs`と新規screen module（現Rust接点はinternal-anchors F1/F5/F6）
- A2: 属性/欄数値は既存protocol/constants.rs::ffw/is_attributeとACS F2/F4/F9/F12。表の出所はacs-numeric-observations.json
- A3: 新geometry/cell/field/公開snapshot/参照・検索/入力検証のファイルはdesignで確定。現screen実装は無い
- A4: Codec::encode_dbcs_char/encode、katakana集合、base ErrorCode/widthの注意はinternal-anchors F3–F6
- A5: 両OS workspace/compiled/native検証はREADMEと既存scripts。元repo dist/旧APIは使わない

## 実装時の注意
screen内容/query/host rawをDebug/Displayへ含めない。As400Error自体は任意messageを持てるためsafe固定診断をscreen側で担保する。private rawを保つことと公開maskは別。変換表/原典codeを持ち込まずnumeric事実のみ。通常build/testはACS/Java/Node/元repoを起動しない。

## design への申し送り
新native型の所有、typed control/continuation、field静的情報と編集状態、query単位・秘匿・量/走査上限を確定する。署名数字/DBCS eitherの完全editingをこのpure sliceで成功したとはしない。非表示色の情報保持例外は全32実plane観測の証拠を示す。旧JS sentinel/全member/trim/offsetへ無条件に合わせない。UIは対象外であり、見た目/実キー/IMEの成功は後続へ残す。

- F14 (T5): Field5250.checkModulusFieldへ実際の0..255 byteをchar単位で渡し1410件を別JVM二回観測。最初の1400件は従来u16数値のlow byte射影とも同結果、追加は各kindの1/2/34/64/256桁。長欄はFCW8220 pureを全FCW数と共に渡す。1byteも実際の合法な長さ1FieldのcheckModulusFieldで観測しtrue。初回にlower modulusCheckへ直接渡した誤観測falseを破棄し、全1410を再度二JVMで採取。scratchの初回FCW/count誤りは訂正後に再観測。通常numericはscreen-checksum.json、実装/Java sourceを持ち込まない
