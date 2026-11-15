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
