# 決定記録

## D1: full-value strict変換は既存の保存用text変換から分離する
- 背景: 親design/architectureはBOM/NELを本文として保存し、置換/不正列/Unicode往復不一致を拒否するallocation不要のcount/emitを求める。既存text APIはBOM除去/NEL正規化を持つ
- 決定: StrictCodecのUTF8出力slice APIを新設し、callerが消去owner/予算を持つ。mixedは完全な値として最後のDBCS stateを拒否し、~~境界位置の冗長SO/SIは許可~~ → Sourceのmode別制御に従う（D3で訂正）、pair後半SO/SIはdataとする。純DBCSでは全pairをdataとして扱う
- 影響: 既存Codec/text public挙動は変更しない。native full-value admissionでありstream/chunk decoderの契約ではない。通常CargoへACS/Java/Nodeを入れない

## D2: SBCS dense表のFFFDを推測で分類しない
- 背景: 内部authorがdense SBCSにvalidity bitが無いことを確認し、genuine FFFDと未定義を表だけで同定できないと報告した。DBCSはMapping::getのOptionを保持できる
- 決定: rootが実ACS ConverterImplRemote CCSID37/273/290/1027の単byte256値とUFFFD encodeを2fresh JVMで観測した。全SBCSでFFFD出力0、UFFFD encodeは3Fで戻すとU001A。子verification/t1-sbcs-source.jsonへ合成数値だけ保存する。DBCSはNoneとSome(FFFD)を内部helperで区別する
- 影響: 追加の一次lookupを1回として記録する。未確認のdense表をFFFDという値だけで『無効』と一般化しない。root以外は原典/実機/Cargoを触らずinternal authorを進める


## D3: ACS実測で判明した有効scalarとmixed shiftを追加T6で訂正する
- 背景: rootが実ACS ConvTable930/939/1399/MixedMap/290/1027と内部SBCSクラスを直読した。930は1000930、939/1399は5123をSBCSとして使い、単独290/1027とは違う。単byte/Euro/shiftの合成入力を別々のJVMで2回ずつ測定した。既存UCM由来table/Codecの未知表現とSourceを同一と扱えない
- 破棄: ~~既存Codecの全公開挙動をそのまま正典として維持する~~、~~SO/SIはmodeに関わらず制御である~~を撤回する。ACSはSB modeではSOだけが制御、DB modeではSIだけが制御。SBのSIはliteral U000F、DBのSOはpair先頭data。既存Codecは両方を一律に捨て、Sourceの有効情報を失っていた
- 決定: T1新strictは直ちにSource mode規則を採る。次の独立T6で共有Codec ownerのmixed930/939 Euro E1↔U20AC、pure290/1027とmixedのSO/SI scalar mapping、mixed dispatchを訂正する。T2はT6完了も待つ。T1に後続修正を混ぜて単一taskの点検を曖昧にしない
- 例外: Sourceが複数の未定義byteをSUBへ潰すことも観測した。strictは未定義を拒否し、通常Codecの可視FFFDをSUBへ機械的に置換しない。Sourceが捨てた情報への例外であり、EuroやSIのgenuine scalarと混同しない。DBCS全表のACS一致をこのSBCS/shift観測から主張しない
- 影響: 子planned5からcoding中にT6を追加した事実を保持する。初期planned指標を書き換えず、coding完了時は実際の6件を記録する。旧数値契約の必要な箇所だけ原典事実で訂正し、旧根拠は取り消し線/参照で残す。原典/実機/secretを通常Cargoへ入れない。追加一次lookupはSBCS/shiftの同一論点として1、詳細のclass/実行回数はreceiptに残す


## D4: T1の通常/反証/Node無しと独立点検を確認してcommitする
- 結果: Linux/Windowsともebcdic4 test binariesで22 passed/failed0/ignored0、同じ4成果物のNode無し再実行22 passed。別構成/再実行を独立test件数へ加算しない。Linux fmt/clippy/workspace client型検査、Windows native MSVC clippy/test成功。receiptはverification/t1-linux.json/t1-windows.json
- 反証: BOM/NEL変化、endian、奇数UTF16、shift終端/誤ったSO dispatch、SBCS/DBCS best-fit、未定義pair置換、encode/decode部分書込み、suffix変更、count時heap allocationの13変異を各targeted testが実行失敗で検出。compile failureは加算せず、全mutation復元後にLinux一式を再実行した（t1-mutations.json）
- 点検: authorと別contextのT1 taskcheck R1はCHECK ok/FINDINGS0。Source観測はroot、内部reviewは原典照合を含まない。既存Codecの挙動変更はT6へ分離し、次は依存上T6を実施する
- 制限: 新strict純粋処理の合格。program/認証/実機/GUIの合格ではなく、T6のSource owner補正も未完了。child正式test/reviewとparent統合test/reviewはまだ別に必要


## D5: hostserverのraw文字とHODの表示/stream converterを同一視しない
- 背景: rootが過去ebcdic research F7を再読し、HOD CodePage/HODByteToCharConverterとACS同梱jt400の役割差を確認した。実acshod2のCodePage(session2/JIS2004=true)とraw converterを2fresh JVMで測ると、930/939のE1はspace/FFFDへ置換、1399はEuro。SI単独はCodePageでspace、raw converterでは拒否。jt400 hostserver converterは930/939のE1をEuroとして往復、SB modeのSIもliteralとして往復する（t6-hod-scalar-source.jsonとT1 Source資料）
- 決定: raw Codecとprogram strict値は有効なEuro/control情報を保持する。HOD表示が捨てる情報へ合わせて消さない。これはACS情報廃棄の実測に基づく例外であり、HOD terminal parserの全受理規則にjt400を優先する一般則ではない
- 理由 / 代替案: 表示space/FFFDをraw protocol文字へ写すと、program値の情報を失う。HOD converterの例外をhostserver受理の拒否根拠にする案も、Sourceの役割が異なるので採らない
- 影響: katakana/latin表示用helperとterminal parserの制御規則は変更しない。ただし共有decode_byteを通る端末表示の930/939 E1もEuroとなる。HODの空白置換を模倣せず情報を保持する意図した表示差として、既存の全byte観測は改変せず該当2例を明示例外にする。SBCS有効情報とmode-dependent mixed dispatchのtargeted修正に限定し、DBCS全表/全端末設定/実機の一致は未確認。旧ebcdicの『原版の全shiftを維持』判断は取り消し線と当work参照で訂正する

- T6 R1: 独立点検1 mustと全workspace回帰が端末表示への波及の記録不足を検出した。表示契約/試験/変更境界を上記に同期した。期待値だけを無根拠に更新せず、既存HOD観測とgenuine scalarの双方をassertする。HOD役割差の追加一次lookupは1（D3の1と合わせcoding計2）。

## D6: T6の共有変換と表示例外の検証を完了する
- 結果: Linux workspace default493/client537、Windows native MSVC default492/client536、各failed0/ignored0。構成間は重複するため足し合わせない。両OSのebcdic compiled Node無しは各5 binaries/26 passed。fmt/clippy/型検査成功、receiptはverification/t6-linux/t6-windows
- 反証: Euro decode/encode、literal control decode/encode、SI/SO mode誤り、pure SBCSへのEuro誤適用の7変更が実行失敗となる。最初のpure拡張変異はMixed guardを残したため同値で検出不能だった事実も残し、実際に誤適用を起こす条件へ直して確認した。compile失敗は検出へ加算せず、全復元後ebcdic26件を再実行した
- 点検: T6 R1の1 mustを修正して記録し、R2 CHECK ok/FINDINGS0。追加一次lookupのcoding累計はD3のSBCS/shift1＋D5のHOD役割1＝2。旧workの観測と数値を消さず、現行判断から取り消し線/参照で同期した
- 範囲: program/CommandClient/実接続/GUI/全DBCSはこの修正の合格範囲外。次はT2の値/基礎型。子の正式test/reviewを代行しない

## D7: exact decimalの桁契約とSourceの寛容なdecodeを分ける
- 背景: rootがT2アンカーの実ACS AS400PackedDecimal/AS400ZonedDecimalのconstructor/Object変換とAS400Float4を再読した。前者のdecimalは1..63桁、scale0..digits、正F/負D、decode符号A/C/E/F正・B/D負。program-value-factsは既存の合成oracleである
- 追加観測: 同じアンカーから独立helperで2fresh JVMを実行し、zonedの末尾以外のhigh nibbleは16通り全て数値12として受理、packed偶数precision2の先頭nibble0..9は受理（0なら2桁、1..9なら3桁）、A..F拒否を確認した。数値receiptはverification/t2-decimal-edge-source.json。plannedアンカー内の確認でありunplanned lookupを増やさない
- 決定: zoned非末尾zoneをFへ限定する根拠は無い。packedはnativeの宣言precisionを超えるtyped値を成功へ丸めず固定errorとし、後続CallReplyのraw ownerを保持する。Sourceの寛容な余分桁受理をexact native値へ暗黙移植しない。NaNは既存N6のSource正規化との差を明示してraw bitsを保持する
- 制限: この観測はpure合成数値であり、host業務結果や実接続ではない。T2の実装/検証は継続中

- T2 binary確認: rootは実BinaryConverterの整数/floatメソッドも開き、整数BE16/32/64の18境界とfloat64の8条件を別helper/2fresh JVMで確認した（verification/t2-binary-edge-source.json）。Sourceはfloat64 NaN payloadも正規化する。nativeは32/64ともbitsを保持する限定情報保持差を持つ。CFR jarfilterの初回指定は0classだったためsimple名に修正し、実ファイルを開いてから確認した

## D8: T2のnative値/引数/名前/予算を検証してcommitする
- 実装: 新規program公開moduleとebcdic直接依存、fixed error、14予算、用途付き名前、能力/引数とValueType/消去所有値を追加した。strict固定textは明示padding、最大63桁decimalはexact scale拡張、整数/floatはBEとraw bits。encoded procedure内部NULも先行拒否する。互換adapter/初回移行は追加しない
- 原典/数値: rootが実ACSクラスを再読し、既存60decimal/32sign/8float32と追加18integer/8float64/32decimal-edgeを内部oracleとして再利用した。合計158条件を独立unit test件数へ水増ししない。NaN payload32/64の4例保持、packed合法非zero余分桁9例のprecision拒否をSourceとの差としてD7に記録した
- 結果: Linux/Windows native MSVCともhostserver pure68/client112（構成は重複）、failed0/ignored0。各pure13 binaryのNode無し再実行68件は同一testの再実行として区別する。Linux fmt/clippy/workspace client型検査とWindows clippy成功。最初のLinux clippyのstyle2件はreceiptを残し意味を変えず修正した
- 反証: endian、正負sign、31桁誤制限、zero scale、precision余分桁、procedure NUL、lowercase名前、service閾値、旧DS null、Value32幅、無制限budget、短いcaller出力の13変更を実行失敗で検出。compile errorは数えず全source復元後program_values13件を再実行した。receiptはverification/t2-*
- 点検: authorと別contextのT2 taskcheck R1/R2は共にCHECK ok/FINDINGS0。rootのclippy2件はtaskcheck指摘と混ぜない。T2の予定外探索0、coding累計のunplanned lookupは2のまま。正式child test/reviewとparent統合検証は未完了
- 次: T3 RLEのcount/emitと仮想zero suffix。実接続/GUI/業務callを本T2の成功で代行しない

## D9: RLEは宣言長と切り離し、pair走査のACS事実でcount/emitする
- 原典: rootが実DataStreamCompressionのcompress/decompress全メソッドとRCCallProgram request/replyを開き直した。escape27二重化、escapeを含まないpair>=5反復、count65535で分割、非反復でも2byteずつ進む。圧縮前のplain最大領域を作らず、入力＋仮想zero suffixを参照する
- 追加観測: 新helper/2fresh JVMでdecode12case×declared4種=48、encode5を確認した（verification/t3-rle-edge-source.json）。Sourceは空compressed、不完全escape/repeatを拒否し、count0 repeatは展開0、count1は2byte、repeat後半のescapeもdataとして受ける。先頭literal1byteでpair位相が変わる例は圧縮不能、先頭escapeの例はescape処理後に反復を検出する
- 決定: native count/emitは構造全体と実展開予算を検査してからcaller出力へ書く。declared lengthをcodec引数にせず、宣言・要求・実長の別管理はT5返信ownerで行う。空compressedは拒否、zero-countは受理する。1024byte閾値と最終wire usage選択はT4で適用する
- 範囲: T3のplannedアンカー内の追加確認でunplanned lookupは増やさない。helperは合成入力だけで、live/業務通信を行っていない。実装/検証は継続中

## D10: T3 RLEのcount/emitと仮想paddingを検証してcommitする
- 実装: 新規rleの6 pure関数でborrowed count/emitとBudget付き消去所有を分離した。入力＋仮想zero suffixを走査し、短くなる候補のみ採用、count全検査後にemitする。declared長をAPIへ持たず、count0の合法streamとemptyの不正streamを区別した
- 結果: Linux/Windows native MSVCともhostserver pure75/client119、failed0/ignored0（構成間は重複）。各pure14 binaryのNode無し75件は同じtestの再実行。Linux fmt/clippy/workspace client型検査とWindows clippy成功。7つの新testは既存6 RLEと追加53edge、12 reply/24 request数値例、独立境界を使い、条件数をunit件数へ足さない
- 反証: pair閾値、最大count、escape二重化、pair位相、仮想suffix値、count endian、zero-count拒否、late malformed部分出力、展開予算、非短縮採用、非採用時出力変更、pattern後半escape誤解釈の12変更を実行失敗で検出した。compile errorは数えず、全復元後program_rle7件を再実行した。verification/t3-*に記録
- 点検: authorと別contextのT3 taskcheck R1はCHECK ok/FINDINGS0。予定外探索0、coding累計unplanned lookupは2のまま。全pure programの正式test/reviewはT4/T5後に行う
- 次: T4の属性/command/program要求とPreparedRequest。閾値1024/usage/zero trim/correlation bindはそこで実装し、このpure RLEの成功を通信や業務callの合格へ広げない

## D11: T4要求は通常headerと未bind相関を持ち、metadataを先に分離できる
- 原典: rootが実ACS RCExchangeAttributesRequestDataStream/RCRunCommandRequestDataStream/RCCallProgramRequestDataStreamを再読した。属性は34byte、client CCSID13488/NLV4桁/version1/予約0。commandはDS>=10でCP1104+CCSID1200、それ以前CP1101。programのmaxはinput/output容量の大きい方で、outputはusage22、非outputの圧縮閾値はmax>1024、未採用時は元inputの末尾zeroだけを省略する
- 追加観測: own typed text helper/2fresh JVMで属性1/command45条件を確認した（verification/t4-request-text-source.json）。46 frame全てheader attributes/instance/correlation初期0。空text、ASCII、非BMP/BOM/NELを含むDS>=10 textを合成入力として使い、既存raw3byte constructor oracleと混同しない
- 名前確認: LibraryList/Currentのwire tokenの根拠がアンカーに不足していたため、実QSYSObjectPathNameのpath解析とProgramCall.setProgramを追加で開いた。pathの%LIBL%/%CURLIB%は*LIBL/*CURLIBへ戻り、getLibraryNameを通常program要求へ渡す。nativeはpath APIを持たず用途付きLibraryを直接符号化する。追加lookup1、coding累計3として記録する
- 決定: 完全frameの検査/予約/emitをlease前に終え、PreparedRequest::into_partsでreply metadataとbindable frameを所有移動で分ける。bindは相関4byteだけをpatchしてSecretBytesへ移す。H1 factoryやraw socket公開を変更しない。実装/検証は継続中

- T4資源の具体化: logicalな引数input/output合計と、同Budget内の実frame/metadata確保の累積は別に検査する。frameはper-argument8MiBを適用せずFrameBytes16MiBを使い、checked(frame bytes + output metadata storage)をTotalBytesへ先課金する。同Budgetの先行owned値確保の課金は残るので、cap最大値の全組合せを受理する保証ではない。borrowed元inputを新allocationとして再課金しない

## D12: T4のpreflightと完成frameの所有移動を検証してcommitする
- 実装: 属性/command/program要求、MessageOption/Nlv、PreparedRequest/BindableRequest/ReplyPlanを追加した。入力/名前/寸法/能力/全budgetを送信前に検査し、完成frameとoutput metadataだけを保持する。相関bindは4byte patch+所有移動だけ。metadataはrequested出力容量をwire maxとは別に持つ
- 結果: Linux/Windows native MSVCともhostserver pure86/client130、failed0/ignored0。各pure15 binaryのNode無し86件は同じtestの再実行であり構成間を足さない。Linux fmt/clippy/workspace client型検査とWindows clippy成功。新規11testはSource属性1/typedcommand45/旧rawcommand15とprogram168（162一致、旧DS Null6明示拒否）、独立境界を確認する
- 反証: option DS11、inout DS5、属性CCSID、command DS/CP、output/null usage、RLE閾値、zero省略、wire最大長、bind endian/heap、lateinvalid heap、frame8MiB誤制限、metadata課金、library token、UTF16 unit count、requested容量との混同の18変更を実行失敗で検出した。compile errorは数えず全source復元後program_requests11件を再実行した。verification/t4-*に記録
- 所有/保証: Systemへ変更無しで委譲するtest専用allocatorは対象threadだけを計測し、bindとmetadata移動0allocation、lateinvalid時frame0allocationを確認した。productionにunsafeやallocation hookを追加しない。caller/OSコピーの消去保証へ広げない
- 点検: authorと別contextのT4 taskcheck R1はCHECK ok/FINDINGS0。rootのQSYS selector追加lookup1によりcoding累計unplanned lookupは3。内部authorの予定外探索0と区別する。子の正式test/review、実接続/GUIは未実施
- 次: T5 terminal返信/診断のraw ownerと範囲検査。後続clientは受信frameの16MiB上限もprefix時に適用する必要があり、pure要求/返信の成功だけでH1 transportの32MiB受信上限が自動的に下がったと扱わない
