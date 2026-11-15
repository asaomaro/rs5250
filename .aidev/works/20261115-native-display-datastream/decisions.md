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
