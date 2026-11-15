# 決定記録

## D1: 親T10の次の未実装領域をfull×autonomousで進める
- 背景: native画面のworkを23761c1でlocal deliverし、命令適用はまだ存在しない。ユーザーは確認事項があるまで全タスクを自律継続し、taskごとlocal commitするよう指示した
- 決定: 標準表示datastreamと画面適用を次のworkとし、research→design/architecture→tasksで範囲とseamを確定する。初回移行/旧API互換を入れず、新規製品のnative境界を所有する
- 理由 / 代替案: 複数命令・状態機械・公開/秘匿・既存画面基盤へ影響するためlight条件に当たらない。旧screen workやTS型契約へ戻す理由はない
- 影響: dependsOnは20261115-native-screen-model。親T10/全体rewriteは未完了。途中push/PR、host資産変更、秘密ファイル読取を行わない

## D2: 接続直後bufferを実機表示到達の証拠から外す
- 背景: 前work F13のHACL欄count>0待機はlocal既定1欄でも成立し、live proxyで短待ち時のGDS受信0を観測した。5秒待ちと実FFT待ちではGDS表示body881と実入力2欄を別runで確認できた
- 決定: 過去field1の数値は履歴に残し、host表示由来との主張を撤回する。前workのF13/evidence/検証記録/公開手順を同期し、新F7のGDS受信＋FFT2/HACL57を有効な限定観測として採る
- 理由 / 代替案: 接続flag/初期bufferの見た目だけでは表示データ到達を保証できない。原典と新実測が過去記録より上位。旧待ち条件を延長しただけの結果を確定条件にせず、実受信を必須にする
- 影響: source/native試験に変更無し。前workのCargo159/158やACS合成数値は影響を受けない。新workの実機同等性/全書式完成を主張せず、secret/画面payloadを保存しない

## D3: 実測4桁Unicodeを表現できるよう画面span構造を見直す
- 背景: 前workのmodelはColumns One/Twoと単一Trailで設計したが、F13でUnicode補助文字が実コアの2経路/二JVMで4物理桁を使い次文字が4起点となった
- 決定: 前work D2/D4の「1/2桁だけで全scalarを表せる」という暗黙の上限を破棄し、本work designで4桁を含むspanと全consumer/秘匿closure/費用/Unicode formを同時に見直す。現時点では実装をまだ変更しない
- 理由 / 代替案: ACS構造に合わないという理由で4桁を2へ縮めない。public surrogate charや冗長spaceを足すadapterで偽装せず、意味scalarと物理spanの独立を型で維持する
- 影響: model/reference/search/validationのpaired変更と既存fixture/境界/変異をtaskへ含める。旧Node互換/移行処理を追加する判断ではない。One/Twoの既存native試験は旧限定範囲の履歴で、新しい4桁対応済みとは扱わない

## D4: 作成時の欄規則と保持状態の不変条件を分ける
- 背景: 前workのFieldSpec/ScreenはcheckFieldLength等の新規作成規則とToのstandard-list上限をconstructorへ適用した。F14ではACSが既存欄の長さを保ったままFFW更新し、初回作成では不正となる長さ1 signedや将来progress先を正常に保持した
- 決定: 「保持済みmetadataは常に新規欄作成規則を満たす」という前提を撤回する。designで入力の作成判定と、更新後のgeometry/本文/秘匿/有限参照の安全を分離し、現modelの制約を見直す。具体APIはまだ確定しない
- 理由 / 代替案: ACSが受理した更新を新規作成validatorで拒否して空画面やNACKへ変えない。別の互換専用constructorや正体不明のbypassflagで条件を散らさず、producer/consumer共通の構造を明示する
- 影響: 旧長さ270目標は作成判定として残す。navigationは未解決progress先にboundedなtyped errorを返す等の契約を設計し、private stateを表示できない理由へしない。全Taskへpaired変更を計画する

## D5: protocol状態をprivate物理frameに所有し、公開画面を有界に投影する
- 背景: 部分上書きやUnicode/EBCDIC混在はsemantic char/RawGlyphだけからwire fallbackやUnicode overlayを逆算できず、F13の4桁とF14の欄保持もある
- 決定: 更新の真実はprivateな物理host byte/属性marker/NLS/Unicode wire-unit overlayと欄/controlに置く。Screenはそこから作るimmutable投影とし、publicには従来の秘匿walkerを使う。物理spanはOne/Two/Fourへ拡張し、作成validatorと保持shapeを分ける
- 理由 / 代替案: 字句charだけを真実にして部分wire更新を復元する案、public surrogate/空白のadapterで幅を偽装する案、旧全plane/旧TS型を公開する案は採らない。wire UTF16 unitは真正なprivate protocol状態で、保存用Stringの互換表現ではない
- 影響: model/reference/search/validationと全paired試験を一taskで修正する。projection/clone/命令/保存は同じcallのWorkへ課金する。読み手はScreen/rawのpublic escapeを使わない

## D6: native保存形式を一つ定義し、ACS/旧Nodeのobject形式を読まない
- 背景: F9/F10のACS保存はJava serialization+deflateで、fullでは後続READを消費する経路も観測した。ユーザーは旧形式互換/初回移行不要を明示した
- 決定: 有界でversion/長さを持つnativeの物理frame/control保存形式を定義する。正常な自身の保存/復元とACS state効果を比較するがACS/旧Nodeのreaderは作らない。末尾の別READはnative frame長の外として保持する
- 理由 / 代替案: 独占物のobject形式/旧JS形式を互換のため持つ根拠がない。圧縮/Java object無制限復号を持ち込まない。末尾READを落とさない選択はF10で確認したACSの情報破棄に対する限定例外で、全restore挙動の独自化を正当化しない
- 影響: GDS/Telnet framingは既存ownerを使う。hostがnative積荷を返す実操作相互運用は後続Sessionへ明示的に残し、このworkのpure roundtripをhost相互運用合格と呼ばない

## D7: message待ちを協調的な正常結果として返す
- 背景: F17ではWEC後のWTDが実際にWAITINGとなり、ackで再開した。pure処理でthread waitを行うとUI/通信と切り離せない
- 決定: メッセージ確認待ちは失敗でなくAwaitingMessageAckとして有効prefixをcommitし、上限内のowned continuationをprivateに一つだけ保持する。ackはmessage保存領域を戻して同じrecord文脈の残りを再開し、Work/入力/effectsの累積予算も引き継ぐ
- 理由 / 代替案: 待ちをerrorとしてrecord全体をrollbackするとWEC表示も消えてack不能になる。無限waitや無制限queueを作らず、保留中の新recordはBusy、通常errorはその試行区間をatomic rollbackする
- 影響: apply/ack/保存の境界と正常suspend/失敗をdesignで明示する。UIのFキー/編集全体は後続、現在はpure domain ackのみ。原子的失敗と正常prefix commitを混同しない

## D8: ack失敗の完全rollbackと論理owned byteの課金を固定する
- 背景: design round1が上記二点をshouldと指摘した
- 決定: ack+再開を一つのatomic試行とし、失敗時にはack前のmessage/continuation/counterへすべて戻す。失敗continuationはfatalとしてcallerが破棄し、自動retryしない。retainedは現stateのowned長、workingは開始stateと全新規予約の単調和で、共有tape/moveを重複計上しない
- 理由 / 代替案: ackだけを先にcommitすると失敗でmessage保存を失う。byte数をRSSやallocator内部と混同すると境界を実装できないため、size_ofと明示slice長の論理費用で固定する
- 影響: designへ数式/所有対象/再開と失敗の境界を記載しround2へ提示する。sourceの新しい主張や旧形式compatを足す変更ではない

## D9: Unicode幅のcanonical kernelを実測数値で固定する
- 背景: designの物理span producerを具体化するためCodePage.IsDBCSChar overloadをrootが直読し、F20でPS経由とclassifier経由を全65536unit×3CCSID×二JVMで比較した
- 決定: fm=null/default accented=falseのcanonical unit幅をprivate numeric tableとして持ち、scalarへまとめる時にunit幅を合計する。Rustの一般Unicode幅へ置き換えない。SBCS GUIの任意FontMetricsでの幅選択は後続UIの未確認とする
- 理由 / 代替案: 書込みsourceに幅byteは無く、現baseの文字幅だけではACSの54089 wide unit/補助文字Fourを再現できない。field encodingや公開StringにJava char互換層を作る方法は採らない
- 影響: design/architectureに根拠とprivate ownerを補足。上流doccheck design max2は消化済みのため3回目を起動せず、T6実装taskcheckと最終reviewで追加の具体化を点検する

## D10: 保持shapeからglobal progress走査を除去し、費用を2fへ合わせる
- 背景: T2で現在のstandard-list数をconstructor制約にしないため、専用の全欄progress検査passが不要になる
- 決定: 空になった走査を残さず撤去し、Screen constructor Workを3n+2f+hidden長合計+2×wide桁合計へ合わせる。実在するshape欄走査とhidden適用欄走査だけを数える
- 理由 / 代替案: 古い予算定数を維持する目的の無意味な走査を持たない。maxWorkのexact/one-less試験と全consumer/docを同期する
- 影響: T2でfield/create/retained/navのpaired試験と共に検証する。保存済み旧数値のfield length真理表自体は変更しない


## D11: constructorは未受信の空frameとし、必要なownerだけを段階追加する
- 背景: T3の初期画面候補はCU後のmarkerを含んでいたが、F21で未受信constructorは全Nullと確認した。まだ適用入口/Applied/overlay producerは実装しない
- 決定: constructorはnormal24×80の全Null・欄無しとする。初期のpublic attribute20はnative既定で、ACS初期ColorPlane0との色同等性を主張しない。T3 query費用はScreen headerとcells/fields/hidden、Applied ownerが成立するT4でApply出力費用のheaderへ拡張する。NLS/Unicode役割はproducerを追加するT6で導入する
- 理由 / 代替案: CUはhost命令による状態遷移であり、未受信時に実行したことにしない。未使用variant/stub/allowで未来の機能が完成したように置かない
- 影響: 設計の最終API/所有契約は維持し、T3段階の動くconstructor/queryだけを点検する。F22のSave prelude/lock数値はT5/T7の具体試験へ使う


## D12: T4は動作するWTD seamを公開し、制御とNLSは実装時に追加する
- 背景: T3はconstructor/queryだけで、T5のWCC/制御やT6のNLSはまだ無い。一括で未実装入口を公開すると成功の範囲が分からなくなる
- 決定: T4のapply_recordは完全GDSのopcode2と標準WTDの実適用を追加する。zero WCCのcursor/keyboard依存はF27の実前処理を含み、非zero WCC、WEA/NLS、他opcode/commandは具体的なUnsupportedとする。Appliedは現時点でowned Screenだけを持ち、Effect/Progressは実使用するT5で追加する。出力予約headerはsize_of Appliedへ進める
- 理由 / 代替案: no-opで将来制御を受理しない。SOHのbidi/自動画面反転/非zero resequenceなど別機能の未実装は明示して拒否し、対応表へ残す。cursorMoveInputはFCW cursor_progressと異なるcontrolとして保持する
- 影響: T4の数値比較はF23の未受信initial条件を使う。最終designのWCC/NLS/他制御はT5/T6で完成させる。新規製品のAPIであり旧Node互換ではない


## D13: SBCS表示controlの実測を優先し、先頭07の情報破棄だけを例外にする
- 背景: T3はSBCS SO/SIをcodec charとして公開したが、F28でACSは表示spaceと判明した。先頭07もHost20/TextDELという非可逆な処理だった
- 決定: T3の「SBCS表示に汎用codec charを常に使える」前提を破棄し、display固有control mappingをT4で適用する。F30で確認したdecoded scalar単位のNBSP/C0/C1/FFFD等の表示補正を共通helperへ集約する。SO/SIをDBCS shiftとして誤分類せずrawを保持してspaceへ投影する。先頭07だけはnative raw07を維持し、ACSと同じDELを表示する
- 理由 / 代替案: 原典と二JVM実測がT3の過去決定より上位。先頭07を20へ捨てると元byte情報を失うことを実測したため、AGENTSの情報保持例外をこの位置/byteだけに適用する。専用の旧形式adapterや無目的なplane複製は作らない
- 影響: 旧T3 glyph U000E/U000F期待を訂正し、control36caseを通常数値試験へ切る。HostPlane完全一致の主張は先頭07例外を明示し、textはmixed3の先頭07を除くPS一致と、独立CodePageのDEL一致を別に確認する。00はnative Nullの構造を保ちtextはspaceとする

## D14: GDS構造検査の単一coreと、run単位の安全な境界を使う
- 背景: 既存parse_recordの動的WireError診断は厳密Working予約前にallocationする。F29では物理plane末尾のwrapが1byteごとでなくwriteString run単位と判明した
- 決定: protocol/gds.rsにnoallocで固定errorを返すcrate内coreを作り、既存native wire入口とDisplayで共有する。Displayは動的WireErrorを生成せず固定診断へ変換する。通常data/TDはrun全長を先行検査し、越境はatomic InvalidAddress、正しい終端のmoduloとEA非moduloを区別する
- 理由 / 代替案: headerの検査規則を二重実装しない。既存native診断の整形はその公開入口の責務で、旧Node互換のためではない。ACSの配列例外をpanic/部分commitとして再現しない
- 影響: T4対象にprotocol/gds.rsを追加しtaskcheckで同じ差分として確認する。実装アンカーの不足によるunplanned lookup1をcoding承認時に記録する。rootが原典を開き、通常試験は数値だけを使う


## D15: Cancel応答をflag2=0へ訂正する
- 背景: designのSendRecord節がSave/Cancelを一律CLIENT_FLAG2と書いていたが、sourceとF33の二runでCancel10のflag2=0を確認した
- 決定: 「CancelにもCLIENT_FLAG2を付ける」という過去の表現を破棄する。Saveは80、Cancelは0をbuilderへ明示し、Telnet escape/EORはcallerへ一度だけ任せる
- 理由 / 代替案: 既存wire helperの定数はcaller policyであり、ACSの実際の応答を上書きする既定値ではない
- 影響: T5 CancelとT7 Saveを別のexact header試験で固定する。通常GDS parser/flags APIを旧Node互換へ戻す変更ではない

## D16: メッセージ表示のack要否を公開effectsで示す
- 背景: WECだけでrecordが完了してもerrorは残りack出来る。Progressはcontinuationの停止状態であり、MsgWaitingライトとも異なる
- 決定: Effect::ErrorMessage(bool)を追加し、WEC開始true/ack・CU解除falseを実際のcallerへ伝える。CFでは保持。nested WECとerror中のgeometry変更は現在の単一保存領域で黙って処理せず明示したtyped失敗とする
- 理由 / 代替案: ack要否を知る実機能のための公開情報で、test-only getter/stubではない。F35のACS例外/保存残留をnativeのpanic/部分commitへ移さない
- 影響: continuationはProgress AwaitingMessageAck、単独WECはComplete＋ErrorMessage(true)となる。後続Session/UIでReset等へ結線する

## D17: 投影の出力個数上限とrecord通しの累積Workを分ける
- 背景: 同一recordのsuspend/ackが複数のowned Screenを順に返す時、同じCells/Textを加算し続けると出力1個の上限とrecord累積費用を混同する
- 決定: Ledger/limits/Work/Working/input/commands/effectsはcontinuationで継承する。一つのprojection開始時にScreen BudgetのCells/Fields/RawBytes/TextBytesだけを明示resetし、その出力の費用を一度課金する。Work/Query/Matchesを無目的にresetしない
- 理由 / 代替案: 過去に返したScreenの新規予約はWorkingに既に含まれ、解放で返さない。各出力の個数を足してgeometry上限として扱わない。helperごとのfresh Workへ戻す方式も使わない
- 影響: T5対象にscreen/limits.rsのcrate内begin_projectionを追加する。公開任意reset APIは作らず、maxCells1920で複数suspend可かつ累積Work/Workingが増える直接試験と変異を行う。追加owner調整のunplanned lookupを本work合計2として記録する

## D18: operand Readerの動的診断一時allocationも除く
- 背景: T4でGDSはnoalloc coreへ移したが、operand Readerが不足時に既存ByteReaderの動的WireErrorを作ってから捨てる経路を残した。T4の「全確保前」を失敗診断まで含む主張は広すぎた
- 決定: T5でReaderが不足幅を固定metadataだけで先行検査し、既存ByteReaderは成功経路のみ使う。T4のframe/output予約・検証結果は維持し、失敗診断についての不備はこの訂正として残す
- 理由 / 代替案: 小さい一時Stringでも厳密Working契約から無言で除外しない。operandのbyte配置やerror優先を変えるための互換処理ではない
- 影響: 切断されたoperandの拒否がprivate payload-free診断で閉じることを直接試験/変異で確認する


## D19: Unicode欄の返却上限を文字コード指定から独立させる
- 背景: T6で原典の欄metadataを再確認し、最大返却byte数はUnicode指定そのものと別の状態と判明した
- 決定: max_return_bytesをFieldSpecに直接置き、UnicodeFieldはCCSIDだけを所有する。未指定と正の上限を区別し、旧配置のaccessorは残さない
- 理由 / 代替案: 元Node型の都合による抱合せを新規native契約へ持たない。完全READ生成が未実装の段階で静的1文字検査を完全な欄返却byte検証と呼ばない
- 影響: 全consumerと試験を直接更新する。T6の追加探索で本workのunplanned lookupは3

## D20: 宣言長と現在の入力範囲を分け、翻訳済み値から範囲を導く
- 背景: 原典Field5250のUnicode終了位置は現在の表示値で短縮され、宣言長8でも空/Latinで入力長4、混在例で7となる。pending DBCS先頭byteは前の翻訳値を一時保持する
- 決定: native FieldSpecに正のinput_lenを持ち、declared len以下を検査する。参照/移動/入力可否はinput_len、秘匿は宣言len全域を使う。private翻訳値を現在表示の所有元とし、消去時にゼロ化する。lookup/erase/projectionは同じBudgetで実状態から範囲を算出し、cacheを真理にしない
- 理由 / 代替案: raw byteだけから毎回同じglyphが出るという仮定はpending翻訳に反する。これはプロトコルに必要な状態で、旧JS表現の互換planeではない。DBCS補助scalarは幅2、wire UTF16各unitが2幅の組は4幅として保持する
- 影響: T6対象へscreen field/reference/validationとpaired消費側を追加する。追加探索によりunplanned lookupは本work合計4。欄全体のREAD/編集は後続

## D21: native表示はFullUnicodeを有効としたcanonical経路を使う
- 背景: PS5250の翻訳はDBCS sessionだけでなくFullUnicode有効時にも実行される。旧GUI設定の移植を目的に表示分岐を増やす必要は無い
- 決定: 新規native表示はFullUnicodeを常時有効の意味として設計し、37/273を含むSOSIを処理する。canonical幅はD9のまま。表示DBCS/fallbackは測定済み37/273/930/939/1399を使い、未検証のaliasへ同等性を広げない
- 理由 / 代替案: Unicode受理だけを有効にして翻訳を旧SBCS経路へ残すと、実際のPSと異なる状態を作る。任意font metricsやcustom translationはこのworkの同等性対象外
- 影響: native直接期待はFullUnicode条件を明記する。以前の無効条件の測定は条件付きの履歴として保持し、新条件の期待値へ無言で流用しない

## D22: exact短配列の例外をwire上の入力制約とみなした判断を破棄する
- 背景: F37の実GDS経路と独立padded経路の一致により、直接processCommandへ渡した短い配列の先読み例外は観測器由来と判明した。短WECは実GDSで正常表示される
- 決定: F32の「unused errortext取得にwhole record内4byteが必要」という断定を撤回する。nativeは実際に必要な命令/本文の境界だけを検査し、unused errortextのために正当な短い本文を拒否しない。vendor内部paddingやunused buffer自体を再現しない
- 理由 / 代替案: 原典の実受信経路と複数測定を過去決定より優先する。ゼロ本文の拡張WECでpaddingを画面文字にする挙動まで安全なnative境界へ取り込む必要はない
- 影響: T5 controlの過剰検査をT6で訂正し、正常短WECと本当の切断を分けて回帰試験する。従来のatomic/ledger/message保存契約は維持する


## D23: 翻訳の更新区間と実行タイミングを保持する
- 背景: T6 numericに末尾Textの差があり、F42で実際の翻訳対象がdirty半開区間と判明した。全frameの再翻訳は既存pending値や未変更セルを変える
- 決定: private frameは翻訳の更新区間を保持し、書込/WEA/Unicodeなどの実更新と各翻訳時点に合わせて登録・消費する。原典のSize-1を含まない範囲とSizeを含む範囲を区別する。訳済み表示値は現在の状態であり不要な履歴を複製しない
- 理由 / 代替案: 末尾1セルだけのpatchや常時全frame scanでは複数書込と途中翻訳の状態遷移を表せない。過去の全frame走査という要約より直読した区間契約を優先する
- 影響: private所有/Work課金と保存復元T7の対象stateを点検する。既存F37部分上書きとWEA/SOSIの異なる終端を回帰検証する


## D24: 奇数byteのUnicode本文を情報を捨てて受理しない
- 背景: ENPTUI5250.processCCSIDbasedWriteDataは本文byte数/2のunitだけを作り、全byteを消費する。F44の二経路測定で奇数の余りbyteが表示にも次命令にも現れないと確認した
- 決定: nativeのUTF16 WDSFは偶数byteのみ受理し、奇数はpayloadを含まない固定typed失敗としてatomic拒否する。誤ったcode unitへの補完や未使用byteの黙殺をしない
- 理由 / 代替案: ACSの情報破棄へ合わせない例外は実測を要し、今回はF44で確認済み。wire unit自体のunpaired surrogate保持とは別問題である
- 影響: T6切断/不正本文の試験へ明示し、ACSとの同等性表ではこの相違を隠さない


## D25: 崩れた物理spanを別の文字まで巻き込んで結合しない
- 背景: F37/F43の部分上書きで、元のUnicode leadと隣の新しい通常文字の翻訳値が同時に残る。lead flagだけでTwoへ結合すると新しい文字をTrailへ落とし、情報を消す
- 決定: roleと翻訳値の対応が完全な組だけTwo、完全なhigh組/low組だけFourへまとめる。孤立Lead/Trail/Brokenは各physical cellの現在値をOneとして公開する。孤立wire surrogateは公開replacementとしprivate wire unitを保持、scalarとして成立する補助文字は切り詰めない。raw byteはそのglyphが占有する物理cell分だけに対応させる
- 理由 / 代替案: 一般Unicode文字幅で物理occupationを捏造しない。描画重なりのGUI同等性は後続確認だが、immutable公開モデルで隣の独立した値を捨てないことはこの段階で閉じる
- 影響: projection/hidden walkerとpartial overwrite数値の対応をT6で検証し、秘匿対象の宣言長全域はD20のまま維持する


## D26: T6で確定したnative契約を設計文書へ同期する
- 背景: D19–D25の実装時の原典/数値照合で、独立した返却上限・動的入力長・現在翻訳値・dirty区間・部分spanの具体契約が確定した
- 決定: design/architectureの該当段落だけを更新し、現実装と矛盾する宣言長による入力fitや無条件span結合の説明を残さない。確認済み5CCSIDと未対応aliasの境界も明示する
- 理由 / 代替案: 既承認の文書を現実装の意味と異なるまま維持しない。上流designのdoccheck上限2は消化済みで3回目を起動せず、T6 taskcheckと最終reviewへこの具体化を含める
- 影響: source/テスト/ACの対象領域は本T6内で、T7を先行実装する変更は無い。T6完了前に独立点検を受ける


## D27: T6の独立点検4件を原典/実測に従って修正する
- 背景: T6 round1はmust4件を報告した。初回Linux/Windows160件成功でも前方reuse、独立NLS/Either状態、emptyの位置正規化は検証範囲から抜けていた。rootがF50–F52の追加測定と直読で候補を確定し、CLIへ4件reportしてから修正を委譲した
- 決定: init範囲はretained field startを使い、extNLS activeとEither activeをそれぞれ実際のownerに保持する。現在host値から独立状態を推測しない。empty Unicode書込も終了時SBAを正規化する。source例外になるinactive end/SBA0はnative固定失敗にする
- 理由 / 代替案: 初回試験数の多さを根拠に原典/実測に反する実装を残さない。既存のprivate state/ledger契約内に必要な状態を追加し、単なるテスト専用getterや旧形式互換を足さない
- 影響: 19caseの追加数値、失敗時状態保持、重要分岐の変異を加えLinux/Windowsを再検証する。160件の結果は修正前として保持し、修正後結果と混同しない。T6 taskcheckはround2まで、T7はT6 commit成功後


## D28: 欄ownerの同サイズ要求を現在必要な状態に合わせて破棄する
- 背景: D27でEither activeが先頭host値と独立した必要stateと確定した。旧T3試験のFrameFieldとFieldSpecが同sizeという実装形assertは、private stateを追加すると64対56となり失敗する
- 決定: 旧サイズ等値assertを撤去し、実際のsize_of FrameFieldに基づくretained/workingのexact/one-less検査を維持する。FieldSpecへprivate Either flagを押し出したり、必要stateを削って古いサイズへ合わせたりしない
- 理由 / 代替案: 原典/実測が過去のレイアウト上の仮定より上位。複製したfield textや将来用word袋を足すのではなく、現消去に使う1つの独立boolを必要ownerへ置く変更である
- 影響: 修正後の予算は現ownerサイズで再検証し、T6 round2で状態と費用の両方を点検する


## D29: T6点検上限後のWEA上限guardを直接検証して閉じる
- 背景: T6 round2は前4修正を確認し、WEA endのSBA=Size拒否が修正時に抜けたことをmust1で報告した。rootはF53で二経路測定を行いCLI report1の後に修正した
- 決定: WEA value分岐前でSBA>=Sizeを固定InvalidAddressにする。実際のEA末尾→WEAendの2caseをatomic拒否の直接試験へ追加し、guardを除くと失敗する変異を初回検出・元byteへ復旧した。taskcheckはmax2を守り、第3回を起動しない
- 理由 / 代替案: 上限に達したことを根拠に既知不具合を残さない。一方、回数を数えず同じ点検を無期限に繰り返さず、最後の小さいguard修正は直接検証と最終60 reviewへの明示申し送りで扱う
- 影響: 修正後Linux166件とfmt/clippy/diffを確認。Windowsは同じ最終ソースを再検証する。T6完了後はローカルcommit成功を確認してT7へ進み、全workの正式test/reviewはT8後に残す


## D30: message ackで保存前のUnicode占有を失わせない
- 背景: T7のSave実装確認で、message用Save5250にはUnicode role退避が無く、FullUnicode SBCSのDBCS roleも保存されないことを直読した。F54で通常の4桁文字→短message→ackにより元のroleが失われることを二JVMで確認した
- 決定: nativeは元PhysicalCell全体を戻すT6の契約を維持し、ACSが失うUnicode role（および37のDBCS role）まで捨てない。この経路のACS全内部plane一致という前提があれば撤回し、比較の限定例外を明示する
- 理由 / 代替案: AGENTSの情報破棄例外を実測で裏づけた。元の真正wire unit/占有を覚えているのにmessageの一時表示で失わせる必要は無い。旧Java/Node保存readerを追加する話ではない
- 影響: T6のmessage/Four-span復元試験はnative情報保持契約として正しい。T7のSave5250Netとは保存するplaneの範囲を混同しない。コードの移行・互換層は追加しない


## D31: native v1は解決済みphysical snapshotを一形式で保存する
- 背景: T7には安全な自己保存が必要で、Java object/Node形式互換は不要。live frameは未完のdirty翻訳と現在値を持ち、単にdirtyを捨てたり全frameを再翻訳したりするとT6の状態保持を壊す
- 決定: BE固定header48byte（magic/version/header長/total長/CCSID/geometry/領域/field数/選択controls/reserved）、cell12byte、field17byteのnative v1だけを受理し、圧縮/旧reader/fallbackを持たない。reservedは0だけ。Scalarはvalid char、真正WireUnitはu16で孤立surrogateを保持。input_len/field.attributeは派生として復元後算出する
- 理由 / 代替案: 保存時は実owner費用を先予約してsnapshot専用Frameをcloneし、そのactual dirtyだけtranslate、属性finalizeして数える。live frame/control/dirtyを触らない。Translatedは任意に捨てるcacheではなくcurrent protocol ownerで、保存物はその時点までを解決したphysical snapshotである
- 影響: readerは全borrowed header/長さ/enum/field shape/flat-strided boundsをpreflightしてから予約/確保。~~full restoreは旧dirtyを破棄~~（D34により非保存inactiveの仕事も解決する）、partialはtrial current dirtyを解決してからsnapshot領域を重ねる。失敗は元state不変。pendingReadからread_pendingを再設定、extNLS/MC/latch/msg light等runtimeは非保存。cursorVisibleは現nativeにproducer/ownerが無く後続範囲で、stub boolを足さない。Source副作用との差を無条件で無視せず、公開意味・情報保持の限定差を実測/記録する


## D32: 保存で失われるUnicode末尾とrow1defaultをnativeは保持する
- 背景: F57で正常なsource自己保存でも末尾Unicodeがspace/role0へ失われ、start0の非表示属性もrow1defaultから失われることを二JVMで確認した。これは保存前の意味と属性の情報破棄である
- 決定: native v1はcanonical snapshotの真正wire unit/現在translated/占有を保存し、row1defaultも保存して元の秘匿を保持する。末尾runの欠落やSBA1916への残留を模倣せず、復元したrow範囲の正しい末尾（plane末尾なら0）を使う。既知のACS全内部plane/SBA一致という主張はこの経路では行わない
- 理由 / 代替案: AGENTSの情報破棄例外を実測した上で適用する。snapshot format自体はnative独自なので旧object readerやコード表現の逐語移植は不要
- 影響: full/partialの末尾Four glyphとstart0 hiddenのnative直接roundtripを検証し、公開text/秘匿と省略しないwire identityを確認する。cursorVisible等の未実装ownerはこの例外を口実に追加しない

## D33: inactive physical ownerをgeometry変化後も保持する
- 背景: F58で、CU後の小さい画面の外にも旧セルが残りpartial restoreで再出現すると確定した。T5のactive配列だけを作り直す形は必要な状態を捨てていた
- 決定: Frameに明示したinactive owned sliceを追加する。初期未訪問の外領域は暗黙Nullとし、既に存在するflat後半は縮小時に保持、拡張時にprefix/tailを戻す。activeはgeometryと同長で、public projectionはactiveだけ。inactiveはruntimeでありsaved payloadへ足さない。native v1のgeometryは同terminal configが自己生成出来る範囲へ閉じ、~~cross-config交換は未確認として拒否する~~（D36で生成元identityとgeometry上限を分離）
- 理由 / 代替案: ACSに合わせられない理由を現構造のせいにせずownerを直す。field textの履歴コピーや旧Node互換planeではなく、現geometry外に存続するprotocol状態である
- 影響: retained/working/scratchは実inactive長を含め、新ownerの確保前課金とresizeの移動/置換を検査する。frame/control/ledgerとpaired試験をT7対象へ追加し、実装アンカーの不足によるlookup合計は5

## D34: inactiveへ達するdirtyも正しい時点で解決する
- 背景: F59/F60で、CU後やfull normal restore後にもinactiveへの未処理翻訳が残ると確定した。D31の『fullなら旧dirtyを捨ててよい』は非保存runtime ownerの出現で広すぎる
- 決定: dirtyのboundsはactive＋実inactiveのphysical capacityを扱い、翻訳はflat accessorで両方へ届く。CUはpending区間を保ち、clear後のEOR時に解決する。restoreはtrialのcurrent actual dirtyを解決してからsnapshot領域を上書きし、新しいdirtyを残さない。full active保存でも非保存inactiveの仕事を黙って捨てない
- 理由 / 代替案: clear前変換は境界1919のSOをまだ見て別の意味へ変換するため不可。無条件全plane走査やinactive領域の公開も行わない
- 影響: D31をこの点だけ補正し、before/after EOR4caseとfull restore runtime4caseをnative回帰へ切る。Scope変更は本T7内であり、次taskへ先行しない


## D35: 復元したglobal欄定義の再初期化も実operationとして接続する
- 背景: T7初版はmetadata decodeだけで、Source SaveNet.restoreSavedFFT→FFT.setRestoredFFTの接点が抜けていた。F61でpartial物理領域外のOnly/Pure欄もMDT/marker/SOSI/NLS/pair/終端属性が再構築されることを確定した
- 決定: 全復元fieldを定義順に再構築し、SFと共通のkind/pair初期化を使う。marker位置はfield.start-1のcurrent hostを保持し、host0等を有効属性byteへ捏造しない。physical MDTは旧lowbit保持＋saved FFW modifiedならOR、falseでも無条件clearしない。start0ではこのmarker branchをskipする。Only/Pure範囲は動的end、終端補充位置はmaxReturn優先/無ければ宣言lenと分ける
- 理由 / 代替案: これはsourceの明示的な欄format復元処理であり、D32の情報保持例外を広げて省略しない。物理領域外のcurrent dataを一切変えないというT7初版の説明はこのglobal operationの範囲では撤回する
- 影響: frame/field/savedのshared helperと4case回帰、MDT/終端/Only-Pureの重要分岐を変異で検証する。193件成功は接続前として保持し、最終Linux/Windowsとtaskcheckは修正後に行う。正式T7 taskcheck枠はこの一次確認時点では未開始


## D36: 生成元configのidentityと復元先geometry上限を区別する
- 背景: T7 round1がD33のcross-config拒否という広すぎる説明と実装の差をshould1、inactiveは翻訳されないという古いcommentをnit1で報告した。v1 headerはCCSID/保存geometryを持つが生成元alternateを識別しない
- 決定: 契約はCCSID一致と復元先configが扱えるgeometryへの制限とする。両configで扱えるnormal24はalternate設定が異なっていても受理し、保存geometry27をalternate24の復元先へは拒否する。生成元config identity拒否や未実装のorigin fieldを後付けしない。ACSの異なるterminal config間相互運用の確認済みとは呼ばない
- 理由 / 代替案: Native v1という一つの現在形式のshape契約であり、旧版互換/移行層ではない。実装と説明を明確に合わせ、normalの両方向受理とunsupported alternate拒否をnative直接回帰へ追加する。inactiveは公開投影されずactual dirtyなら翻訳されるとcommentを訂正する
- 影響: T7 round1の2指摘を記録し、実動作の変更はせず1新規境界試験と文書/commentを追加する。修正後に両OS/round2を確認する


## D37: Query72の正常no-reply分岐を測定fixtureの長さだけへ限定しない
- 背景: T7 round2はmust1。F55の原典はlength!=6でno-replyだが、実装は測定した5/7だけを列挙して正常4/8等を拒否していた
- 決定: 完全なWSF長さ>=4という既存preflightを通った72は、長さ6だけflagを解釈し、それ以外はreply intent無しでpendingRead/read_pendingを解除する。unknown major/subtypeや不完全なoperandの拒否は維持する
- 理由 / 代替案: 数値fixtureのサンプルをprotocolの全有効範囲と取り違えない。4/5/7/8/20/255で既存READが解除されreply effectが無いことを直接検証し、旧分岐へ戻す変異がassert失敗することを確認した
- 影響: CLI report1後にrootが修正。taskcheckは2/2上限を守り3回目は起動しない。最後の小さい分岐修正は直接試験・変異・両OSで確認し、正式60 reviewへ引き継ぐ


## D38: T8の比較probeは有界stdinと一時的な公開文字digestを使う
- 背景: 同一実機GDSの適用をACSとnativeで比較するが、実画面や秘密・識別子をfixture/logへ残せない
- 決定: 新規検証exampleはversion1 JSON・stdin最大1MiB・4096steps・record最大65535byte。startup opcode0は表示適用から明示的にroute除外する。公開snapshotを使い、全欄の宣言範囲（bypassを含む）とhiddenをspan閉包でマスクする。domain `ts5250-display-public-v1\0`、geometry各u16BE、各physical scalarのu32BEをSHA256へ渡す。sha2は既存lock版のdev依存だけとする
- 理由 / 代替案: 実機入力/文字列/field値を引数や永続ファイルへ渡さずRAM内だけで比較する。liveではdigest自体も保存せず一致boolと安全metadataを記録する。原典側がSBCS/Oneであることを別に確認し、FFW/色/完全controlや未実装Sessionまで比較したと広げない
- 影響: T8実装者がprobe/公開手順、rootが原典側comparator/実機/両OS/native検証を所有する。startup routeは成功apply件数に含めない


## D39: live比較はcanonical ACS設定とactual host表示の範囲で判定する
- 背景: T8初版観測はmetadata用ACS設定を流用してNullPointerExceptionとなり、比較を成立させられなかった
- 決定: D21のFullUnicode=trueを明示し、ACS実値も検査して2接続を取り直す。同一incoming GDSを両OSへRAM経由で渡し、全入力欄masked公開文字digest/geometry/FFT件数を比較する。sourceのOne/未mask control無しとpositive非blankを別に確認する
- 理由 / 代替案: 初期local buffer、例外run、startup route、単なる数値0を実表示合格に含めない。payloadとdigest自体は残さず一致boolだけ保存する
- 影響: F62/安全receiptへ成功2runを記録。比較scopeは匿名SBCS表示の受信適用であり、完全Sessionや新UIの完了には広げない


## D40: 正式testでは固定ソースの最終検証を件数の重複なく照合する
- 背景: T8自身のACが両OS全体/compiled/native/live検証であり、その直後に同じソースで正式testへ進む
- 決定: test開始後に19+4 hashとcommitから実装不変、全ログの件数/exit/ignored、6ACとscopeを再検査し、T8の最終実行結果を採用する。T8での実行時刻をtest工程へ遡及して記録しない。コードが変われば影響に応じて再実行する
- 理由 / 代替案: 同じ成功試験を無理由に再実行せず、compiled/step/変異を新規passとして水増ししない。553の内訳をtest-resultへ明記し、T8観測・GUI失敗の生出力も残す
- 影響: test-result/ACを更新し、承認後に正式reviewへ進む。全移行や実Session/UIを完了としない


## D41: タスク別commit済みのwork全体をdeliverの実装規模として測る
- 背景: ユーザー指示で各実装タスクをlocal commitしており、deliver直前のstageだけには実装全体が残らない
- 決定: workの実装基点b757937から最終treeまでのGit差分を取り、.aidevを除いてfiles/insertions/deletionsを数える。task commitは保持し、全移行が完了するまでpushしない
- 理由 / 代替案: 最終stageだけを0件と測ると本workの実装が台帳から消える。既定branchへ着地済みの事後記録ではなく、ユーザー承認済みfeature上の新規実装である
- 影響: deliver時に同一baseの機械集計を記録し、remote無し・人間レビュー未実施を記す。完了後も親の残taskへ継続する

## D42: 正式reviewのnitは動作不変の責務コメントだけを訂正する
- 背景: control dispatcherのT5時点のコメントがT7実装後も保存応答を後続と説明していた
- 決定: applyが保存返信/query intentとcontinuation所有をまとめる分担へ1行訂正する。コメントを除くテキスト一致を機械確認した
- 理由 / 代替案: must/shouldや動作変更はなくcoding差し戻しは不要。T7/T8のhashは当時検証したsourceの記録として維持し、最終hashを別に残す
- 影響: 正式review nit1を解消済みと記録。全試験/GUI/実機を根拠なく反復せず、最終diff/strictとhashを検査してdeliverへ進む
