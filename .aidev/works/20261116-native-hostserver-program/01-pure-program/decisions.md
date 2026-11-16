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

## D13: 属性の非zero RCを一律拒否とする過去判断を破棄する
- 背景/証拠: rootが属性短返信の未確認点を調べ、実ACSへproxy経由でown接続のclient CCSIDをu32MAX、NLVを0000へ変更した。各2fresh接続でRC260/262、length36/template16、同じ接続の標準object CHKOBJ成功を確認し、local closeした（verification/t5-attribute-warning-live-source.json）。実資格情報/識別子/本文はRAMのみ
- 原典: 実RemoteCommandImplRemote.processReturnCode全switchを追加で開くと、0/256/260/261/262/263/264はreturnして継続、257/258/259はdisconnect+errorだった。rootが先に持っていた『非zero attrs RCはすべて拒否』はこの事実と矛盾する
- 破棄/決定: 親designの該当断定を取り消し線で撤回し、属性だけaccepted-with-warningを型で持つ。raw RCを保持し、known warningをhost拒否へ丸めない。未知RCは継続成功と推測しない。command/programの業務成否をこの属性warning分類で上書きしない
- 未確認: 今回の2経路はともに36byteで、短い属性refusalの実在は確認していない。引き続きminimum36/template>=16の既知契約を使い、fatal RC経路は別に測る。全warning値の実機再現や全host版の確認へ広げない
- 工程/計測: 親requirements scopeを増やす変更ではなく、実測上位原則に従うcoding中の事実訂正である。正式test/reviewは訂正後のdesignを入力とする。属性意味の不足を追加lookup1として数え、coding累計4（T4まで3）にする。T5の内部authorの予定外探索0と混ぜない

- D13追補: own接続のversion0経路も2freshで測り、RC259/36byte/template16、Sourceが後続commandを実行せずcloseすることを確認した（t5-attribute-fatal-live-source.json）。別のrequest template13変更はhost RC0でcommandが成功したので、これをfatal再現と数えない。短い拒否形は依然未確認。受信の既知prefix検査をhostが同じ強さで行うと一般化しない

## D14: legacy CPと可変長message fieldを原典/実機で確定する
- 訂正: rootが初めに述べた『F7がlegacy CP1102を直接確定している』は過剰な断定だった。実parseMessagesはlow byte6/7以外をblind legacy fallbackするだけで、F7単体は1102の根拠にならない。未確認へ戻してから次の実測で確定した
- 実機: rootはACSに属性replyのadvertised DS6/10を与え、read-onlyな標準CHKOBJへのunknown keyword拒否を各2freshで出させた。DS6/option0はCP1102/2messages/旧固定領域exact、DS10/option3はCP1106/2messages/7field領域exactだった。Source高位parserも正常に2messagesを返してlocal closeした。t5-message-format-live-source.jsonに数値だけを保存した。native成功や古いhost実機の再現とは別である
- 原典/合成: 実RemoteCommand.parseMessagesとAS400ImplRemote.parseMessageを開き直し、8個のfictional/synthetic messageを2fresh JVMで確認した（t5-program-message-source.json）。CP1106/7のID3/file2/library0も受理された。L10の観測幅7/10/10を全string fieldの規範とせず、宣言された範囲と数値/型prefixの必要幅を検査する。余分tailはraw+Unsupported、未知CPをblind legacyへ偽装しない
- CCSID: 実CP1106のtext/substitution CCSIDは65535でもSourceが正常に読んだ。Sourceはjob converterで文字を読み、このmetadata値を受理条件にしない。nativeはeager文字化せずopaque metadataとrawを保持し、未知message CCSIDを理由に全replyを落とさない。job/date/userも自動公開しない
- 資源: MessageFields64は1message内、Messages256はterminal内。reply専用Budgetへ移譲raw/descriptor/RLE保持資産を1回計上し、要求側やH1通信量のBudgetと混同しない。明示materializeの新領域は別課金する。logical zero suffixを勝手に実コピーへ変えない
- 計測: legacy discriminatorの根拠不足を追加lookup1として記録し、coding累計5（D13属性意味の4までと別）。単純な宣言長fieldのSourceアンカー内確認は増やさない。内部author予定外探索0と区別する

## D15: T5 raw keeperと診断/属性を検証してcommitする
- 実装: AttributesReply/CallReply/Output/Messageはraw ownerと検査済rangeを持ち、CCSID/RC/宣言/実長/要求容量を別に保持する。未知job CCSIDはmetadata/rawを残しcapabilities None、診断CCSID65535はopaqueなまま受理。uncompressedはlogical zero suffix、RLEはactual長の消去所有。型幅/変換失敗でもCallReplyを保持する
- 結果: Linux/Windows native MSVCともhostserver pure105/client149、failed0/ignored0。各pure17 binaryのNode無し105件は同じtestの再実行、構成間を足さない。Linux fmt/clippy/workspace client型検査、Windows clippy成功。19新testがSource output24/message8、独立範囲/予算/owner/unknown/warning/実幅境界を確認する
- 初期失敗: 新testのslice比較E0277が1件、clippyがrange1/ordinal loop2件を検出した。RHS borrowと同値rangeへ修正、loopはmessage数をoutput iterator件数へ置換せず、全recordを走査してoutput branchだけmapping iteratorを進める形へした。初期記録を残し、compiler/lint件数を独立taskcheckへ混ぜない
- 反証: opaque診断CCSIDの誤拒否、field capのcall累積化、相関無視、出力数、未知usage、RLE実長、非圧縮宣言超過、zero値、warning誤分類、未知encodingのReady化、raw未課金、RLE先行予算、logical総量、CCSID位置、legacy偽装、field/message cap、tail、type/数値prefix幅/unknown flagの21変更を実行失敗で検出した。compile errorは数えず全復元後19件を再実行した
- 点検/計測: authorと別contextのT5 taskcheck R1/R2は各CHECK ok/FINDINGS0。追加一次の不足lookupはD13属性意味1＋D14legacy根拠1、coding累計5。内部author予定外探索0とは別に記録する。根拠はverification/t5-*、親design/decisionsの撤回を含む
- 境界: 純粋な返信/診断の合格でありnativeのbusiness実接続/GUIや全親ACの合格ではない。Interpretation::Supportedはwire envelopeの解釈可否であり、後続clientの接続再利用の保証ではない。次子のC9はSource processReturnCodeに基づくfatal/未知RCの接続状態も別に判断する必要がある。短い属性拒否形は未確認、既知36byte契約を維持する
- 次: 全6taskのcross点検→子の正式test/review→02-command-clientへ自動前進。子完了後もparent統合test/reviewを残す

## D16: pure sliceの正式test/reviewを通し次の子へ進む
- cross R1はCHECK ok/FINDINGS0。codingを6task/unplanned lookup5で承認し、taskチェック6件/指摘1件/delegatedはCLIが記録した。初期planned5を改変しない
- 正式testは既実行の同一source行列を採用し、119 source/assetsと8 include入力をsnapshot化した。共有ebcdicはT6から差分無し。Linux最終workspace build/SCS examplesと専用Xvfb aidev smoke2本が成功し、正式test passed131/failed0を記録した。client/OS/Node再実行とSource条件を水増ししない
- root5観点＋独立正式R1はmust0/should0/nit0。全parent ACの完了ではなくpure sliceの通過。複数ownerの大差分のためレビュー補助を追加した
- review承認でCLI cursorを子02へ進め、parent tasks T1を同期する。子deliverは作らない。local metadata commit成功/clean後、停止せず子02 tasksへ進む
