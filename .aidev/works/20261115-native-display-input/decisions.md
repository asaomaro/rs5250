# 決定記録

## D1: 親T10の入力編集とREAD応答をfull×autonomousで調査する
- 背景: native-display-datastreamを9ba7c0cでlocal deliverし、表示更新/型付きREAD意図はあるが入力編集と完全READ返信は現物に存在しない。親T10は未完了で、ユーザーは確認事項が無い限り全taskを自律継続するよう指示している
- 決定: 本workはnative表示owner上のpure入力編集・入力検査・応答生成を対象にfull×autonomousで開始する。別のUI/transportや旧Node APIへは結び付けず、調査で対象/分割を確定してからdesignへ進む
- 理由 / 代替案: private host/wire/Unicode/欄/MDTを公開Screenから逆算すると前workの所有境界を壊す。一次コードと複数測定から新規利用者向けの契約を決める必要がありlightには該当しない。UIやSessionを先に仮実装して入力規則を重複させない
- 影響: 依存はnative-display-datastream。rootは一次/実機/外部/OS検証を専管、内部索引/独立点検だけを委譲する。taskごと検証/点検/strict/local commit成功を確認してから次へ。中間push無し


## D2: ACS入力比較のcanonical条件をNVTと5250で分ける
- 背景: 最初の比較でdispatcherと直接helperのcursor/変更が一致せず、実classを確認するとPSNVT5250で初期NVTmode=trueだった
- 決定: 原典PSNVT5250.keyDown/ECLPS setterを読み、unconnected合成5250観測はsetNVTmode(false)を明示・検査して2独立JVMで取り直す。prototypeは5250目標から除外する。各経路の戻り値だけで受理を判定せずstate/返信を調べる
- 理由 / 代替案: sourceのNVT transport経路と5250編集経路を混同すると、Source APIの見かけ上のtrueを成功stubとして移植してしまう。直接helperは外側lock gateを通らないためその差も記録する
- 影響: F1–F3/numeric artifactへcanonical条件と差を記録。Rust DisplayStateへ検証器都合のNVT bool/Java前処理を追加する理由にはしない。Session/transportのmode所有は後続で別に扱う


## D3: 実機由来画面の入力比較は送信遮断後のローカル操作で行う
- 背景: 入力/READを実画面条件で確かめたいが、今回はまだSession/認証実装を持たず、合成canaryを実ホストへ送る必要も無い
- 決定: 実接続ACSがactual host表示を得た後、proxy lock下で以後のclient→hostを遮断し、ACK後だけローカル入力を許す。同一受信を未接続ACSへRAM再生した返信と比較し、2接続で再確認する。全upstream send callをmeterしpost-gate転送0/pre-gate正byte/blocked正byteを検査する
- 理由 / 代替案: actual条件と合成だけの条件を混同せず、hostへの入力/サインオン/資産変更をせずに生成された返信を実測できる。payload/返信/hashはRAMのみで、安全metadata/一致boolだけを残す
- 影響: F18の二経路/2接続を記録。Rust比較と実host受理は未確認のまま。実装後に同じRAM検証でnativeを比較する。source Supplementary unit欠落等の新規情報保持差は事実を残しdesignで具体化する

## D4: 測定目標と内部フラグ・fixtureの訂正
内部点検の指摘に従い、F13のexit flag条件をmodifiedかつfieldExitRequiredへ限定した。F16/F20/F21のentry間一致はdispatcher専有keyProcessedを除くことをartifactにも記録した。全state一致という包括的解釈は撤回する。READ timing/保存matrixの手順とAID source key名も補足した（F33）。これは設計承認ではなくresearchの事実記録の訂正である。

## D5: 原典に存在する情報破棄を実装目標と混ぜない
F17/F23/F26–F32で補助scalar片割れ・変換不能plainの置換・snapshotのrole喪失・編集でのstale role・拒否時の既存値消去・~~maxReturnの欄外走査~~（正常走査としてD15で訂正）・literalFF未escapeを観測した。これらの情報破棄とraw過大長source例外は、そのままnativeの成功目標にしない。具体的なnative契約は次のdesignで定め、ACSとの一致と意図した差を試験で分ける。新規current-only製品として旧Nodeや旧native保存readerの互換を追加しない。

## D6: 入力とREADは既存private Frame ownerへ統合する
public Screenをmutable化する案/最後のScreenから返信を再構成する案を退ける。F11/F22で返信時点が最終画面より前、F12で公開画面が秘匿済みと確定した。DisplayStateのtyped一操作入口を採り、受信/ackと同じ予算・private trial・projection後commitを使う。採否はdesignのautonomous approveでまとめて記録する。

## D7: 実測された情報破棄に対するnative規則
Scalarの全UTF16unitと全PhysicalCell/spanを保持する。plain欄で不可逆な代替byteになる文字は操作拒否、Unicode欄は本来UTF16を返しlegacy HostPlane fallbackとは分ける。拒否時にEither型変換で元値を消さず、通常のerror-help/通知とcursorは規則に従いcommitする。~~返却はfield宣言範囲からのみ読取り、maxReturnはbyte上限として適用~~という方針はF37で撤回する。READの長さ/走査はD15へ従い、scalar片割れ/実所有外/過大意味長は明示エラーにする。F17/F23/F26–F32を根拠とする。ACSの範囲外読取/片surrogate返信/役割残骸を残す案は退ける。

## D8: 対象を標準欄と現在受理するnative表示に限定する
対応CCSID37/273/930/939/1399、通常/Only/Pure/Either/Open/Unicode、標準編集/移動/欄完了/既存37AidKey、READ-all/modified/即時/6画面READを対象とする。gridは現在受理するneutral ownerの応答だけで、nonzero grid/continued/wordwrap/Bidi/hex/hostprint/GUI拡張は明示Unsupportedと親への後続にする。完成度を全T10/旧Node互換と混同しない。新UI/Session/transport/IMEは別workのまま。

## D9: 新規native保存はcurrent-only v2へ更新する
runtime exit flagとmasterMDTをnative snapshotへ持たせる。旧v1 reader/互換adapter/自動変換は足さず、version不一致は固定InvalidSavedPayload。復元masterはcurrent OR saved OR（start>0の復元modified欄）とし、F27のstart0/full保存の情報欠落とpartial範囲外現在入力の損失を防ぐ。fieldExited/error-help/Sysreq/一時入力結果はネット保存subsetへ無条件追加せずruntimeに残す。具体layoutはarchitectureで固定する。

## D10: design独立点検のstart0明確化
round1でmaster復元ORのstart0条件にshould1件。D9/仕様を最小修正し、sourceの非zero属性位置に対応する復元modified欄だけが自動trueへ寄与すると明記した。start0利用者編集の保全は保存master=trueで行う。start0のFFW modifiedだけからmaster=trueへ作り直す案は採らない。round2で内部整合を再点検する。

## D11: 共有trialと明示restore subset
入力専用の独立Frameやfield text cacheを作らず、受信/ack/inputが使うprivate transactionのauxを一つへまとめる。Sysreq snapshotはframeの全cell/fieldsを保持するが、復帰controlsは測定済みsubsetを明示し、current master/errorHelp/opcode等を丸ごと上書きしない。新replyはcount→exact emit→既存GDS builder、Telnet escapeはwire ownerに限定する。構造/割当境界はarchitectureの自動承認で確定する。

## D12: 直列10タスク、subtask階層は増やさない
単一private Frame/Transaction/READ/AIDの内部責務が相互依存し、独立deliverできる別seamが無い。researchで当初大きく見えた一括inputを10検証単位に分け、通常tasksと段階commitを採る。subtask familyの追加は見送る（迷えば分割しない規約）。各taskは同じcoreを触るため、並行mutationせず、task独立点検→strict→local commit→clean確認後に次へ進む。最終T10に両OS/live/probe/docsの統合検証を置き、その後formal test/reviewを実施する。

## D13: field_exitedをmessage ackでリセットしない
T1現物確認でarchitecture復元表の「field_exited/error_help/... → ack/error解除false」が曖昧だと判明した。~~message/errorがあるとfield_exitedもfalseへ戻す~~という解釈を撤回する。rootがPS5250.clearErrorMode:884–891/restoreScreenInfo:3714–3764を直読し、fieldExited代入が無いことを確認した。ack/CU/clearFMT/initではfield_exitedを保持し、cooperative ackはerror_mode/error_helpだけ解除する。論理Resetのdispatcherでのfield_exited更新はT8の別経路である。表を最小修正し、T1で保持回帰を検証する。architecture点検2回目で修正箇所の内部整合を再確認する。

## D14: T1実装検証と現在だけの基盤state
T1は共有Transaction/Status、runtimeと保存v2、ReplyBytesの既存Cancel/Save生成境界を実装した。初回compileのconst Ord::min非対応をconst ifへ直し、既存malformed fixtureのversion2（現在は正常）をversion1拒否へ同期した。rootがpartial範囲外X/current master、Save ReplyBytes exact/one-lessの検証を補足した際、private TranslatedにDebugが無いためassert_eqをmatchesへ変えた。秘密を持つ型へDebugを追加して解決しない。

field_exitedはT1で保存しないruntimeとしてclone/ack/clearの保持を検証するが、実編集consumerはT5で追加する。not(test)だけの狭いexpect(dead_code)を1fieldへ置き、T5でconsumerを作ったら必ず撤去する。consumer追加後はunfulfilled期待が警告になるため、無期限のallowにはしない。Sysreq ownerや入力成功stubは未作成のまま。

Source F36の数値row/initial_recordはcrate内fixtureを唯一の追跡ownerとし、workの観測JSONは元観測digest/fixture参照/2JVM条件へ射影した。rootは射影前に両source raw run、fixture行/初期record、元digestを機械比較した。通常Cargo試験は.aidev/ACS/Java/Nodeへ依存しない。

unplanned_lookups=1: display_probe.rsの網羅error matchが追加ReplyCapacityへ追従する必要があった。T1作者はCargo/CLIを実行せずfreeze後、rootが全検証/4変異を直列実行し、独立T1点検はfindings0。T2着手はT1のlocal commit/clean確認後だけとする。

## D15: ACSのREAD長さを優先し、D7の範囲限定・全欄capを撤回する
T2の原典再読/追加90行(F37)が、D7の一般化を否定した。nonUnicode READは宣言Host長でmaxReturnを無視する。UnicodeはgetLengthの要求unit数（maxReturn非zeroならそのbyte長/2、既定は宣言byte長/2）を満たすまでprivate physical translated planeを走査し、宣言末尾より先も読む。F29のmax20/欄外Zは正常目標とする。これはpublic Screenへのraw出口ではなく、明示wire effectの内容である。

実physical_lenを越える要求は固定ReplyCapacity、Work/ReplyBytes/Working超過は既存Limitでrollbackする。未訪問の隠しcapacityを仮定してゼロを無限補充しない。1Scalarの全UTF16が残budgetへ収まらなければReplyCapacity（入力はReturnCapacity）とし、sourceが片割れを捨てる挙動には合わせない。Unicode保存unitのFFFF fillerはskip、Scalar(U+FFFF)は真正値として扱う。maxReturn>=32768のsource signed長例外/空返信はnativeの成功目標ではなく、意味長/所有/資源で固定拒否する。exact条件はserializerのcount側で決める。

設計本文を上記へ最小修正する。追加factのprimary判断はrootが担当。design/architectureのdoccheckは既定2回に達したため新roundは増やさず、この追加判断と原典証拠をT2 task点検/正式reviewへ渡す。task順を変えないがT2 serializerは実際の0x72/83/GDS6/7へ接続して使用し、未使用helperの許可や公開raw取得APIを増やさない。T3は残screen/13..17/命令順/最終intent撤去を検証する。

## D16: SF完了flagはexplicitではなくderived requires_exitで決める
F38と原典getterの直読がT1条件を否定した。~~modifiedかつexplicit fieldExitRequiredだけでexit_readyを初期化する~~を撤回し、start>0/modified/derived requires_exit（explicit OR signed OR right-blank OR right-zero）とする。rootが呼び出し名からexplicit bitへ意味を狭めた誤りで、独立内部点検が原典照合をしたことにはしない。F14 signed状態と新40行が根拠。T2のfield返信状態整合の修正としてfield.rsとimplicit subtype回帰を追加する。start0除外、FFW unmodifiedへのexact reuseでruntime保持、masterの独立寿命は変えない。

READ欄順はF40の実手順を採る。Source/Nativeの通常field作成は今回の正常fixtureでは同順だが、current native保存で保持されるunordered tableをsortして別の返信へ変えない。first element/strictly-greater searchを有限Workで実行する。F14のdeclared12/dynamic end7混同を防ぐため初期recordとfield metadataを観測artifactへ補足した。

## D17: T2検証・fixture単一所有・限定境界の記録
T2はfield serializerを実GDS6/7とinline72/83へ結線し、T3のscreen intentsだけを残した。count→exact emitは同一walker、effect slot/count/Workingと二巡目Workをpayload allocation前に検査する。D15/D16をコードと観測へ同期した。rootはwire長65535試験の初版field start+lenがactive範囲を越えるfixture誤りを検出し、全fieldがgeometry内に収まる37保持field（36*1800+722）へ修正、全native試験を取り直した。これは通常ACSの固定4000byte bufferと同等だという主張ではなくnative wire上限試験である。

5つのsource numeric table（470行）はcrate fixtureを唯一の追跡ownerにし、work JSONは元raw観測digest/fixture参照/2JVM条件へ射影した。F14の再現record等、fixtureに無いmetadataはwork側に残した。射影前にrootがrowsと元shaを全件比較し、射影後のfixture digest/元digest/行数対応も機械確認した。normal Cargoに.aidev/ACS/Java/Node読取を要求しない。

T2はLinux全228tests/24binaries、fmt/workspace build/examples/clippy0、独立差分点検findings0。6変異（Unicode要求clamp、plain max適用、derived exit退行、strict-next弱化、Scalar片割れ、effect検査遅延）を各対象試験がcompile error以外の1failで検出し、source byte一致復帰後に全228を再実行した。作者のunplanned lookupは0、T1からのwork累計は1のまま。正式test/Windows/liveは後続T10のまま。

## D18: Screen READの論理本文と測定済みNLS保持例外
F41–43に従い6screen READを実private ownerで生成する。raw Host=u8という現在の受理範囲ではprint高byte変換を捏造せず、neutral gridだけを構造化返信する。6Cの最終rowはSourceどおりfull colsとmarker-before、row length metadataもSourceのtrim由来を保つ。実peerの解釈を推測して書き換えない。

一方6C非最終rowのNLS tailはSource自身が実planeの2markerを捨てると288行で確定したため、NativeはHostまたはNLS非zeroまでtrimを延ばし、全marker/Null spanを保持しrow lengthを実emitへ合わせる。8行を意図した差として明示する。SourceのliteralFF不完全escapeは実TransportのRAM書出しでも同じと確定した。Nativeは全logical payload/LLを既存wire ownerで一度escapeする。新NVT flag/GridPlane擬似配列/Java transport shimを製品へ入れない。

## D19: queued AID footerを実consumerへ結ぶ
F44のとおりcommand完了後、WCC2処理前にqueued replyを生成する。pendingAid/readが両nonzeroのときだけ、通常AIDのkeyboard lock→prefix-onlyまたはfield reply→pending_read/read_pending解除→pending_aid0→lastReadCC2 preprocess→既存control.finish/EORへ進む。reply cursorはpreprocess前の値。special header-only操作（Sysreq/Attn/TestRequest/error-help）はT8/T9の別producerであり、queued payloadの任意u8から捏造しない。

current-only saved v2のpending_aidは0または既存AidKey::codeで表せる34直接byteへ閉じ、未知/header-only byteはInvalidSavedPayloadへする。旧形式/旧値の互換readerを増やさない。prefix-onlyの七Direct AID（Clear/PA1–3/Help/Print/RecordBackspace）とSOH PF判定はT8からも同じprivate helperを使う。

## D20: command footerの所有と同record WCC2のunlock累積を原典へ合わせる
F45に基づきGDS8を13..17と同じ通常命令入口へ追加し、これら6opcodeの空本文は命令context reset/queued footerを実行しない。GDS4の直接full Save、単独ack、Noop/Cancel/messageもprocessCommand footerの所有者ではない。再開する実tapeだけはfooterへ進む。Sourceの同record WCC2観測が既存native preprocessのOR40だけの実装を否定したため、自動cursor保持時はlocal8も落とす。lockedへの明示unlock経路は保持し、複数WTD順序回帰を追加する。既存判断を理由に誤った蓄積を残さない

## D21: T3の検証と数値資産の単一所有
Source screen288/queued240のfull rowsはcrate内fixtureへ一本化し、rootが射影前の全rowsと元artifact SHAを機械比較した。work側は測定条件/fixture参照/digestを保持する。F45の28追加観測はworkだけが所有し、回帰は数値から独立に構成した通常Rust試験で行う。通常テストに.aidev/ACS/Java/Node依存を持ち込まない。T3作者unplanned lookup0、work累計1。Linux全243/25binaries、独立点検0、6変異がcompile error以外で検出され全source byte一致復帰後に再試験。正式test/Windows/live/入力producerはT4以降へ残る

## D22: 入力のHost fallbackは受信表示tableから分ける
F46–49の原典と全unit/scalar観測により、Unicode入力のnarrow uni2sb、wide uni2db、補助pair overloadを入力専用の数値ownerで実装する。既存WDSF fallback tableを流用する案は値が異なるため採らない。µ正規化/monocaseの順序はF46を採り、未指定のaccents/特殊codepage設定を捏造しない。canonical幅とfield制約、真正plain codecは別責務のまま。1399/U10000Eなど実測Source converter例外は固定Encodingで拒否し、panicや片割れを成功目標にしない。データの数値intervalだけを持ち込み、ACSコード/表現は写さない

T4のF47–49によるfallbackの具体化をdesign/architectureへ同期した。既存design/architectureのdoccheckは2round上限に達しているため追加roundを捏造せず、T4内部task点検と正式reviewへ申し送る。外部原典照合はrootが実施し、内部点検へ代替させない

## D23: T4の分類/符号化seamと共有span、単一数値所有
T4はprivate classifyで幅/case/micro/semanticを計画し、呼出元が欄のoperator gateを挟んでからencodeする。実gate/編集/公開inputはT5以降。prefixだけの成功を作らない。projectionのpair/Fourを同じprivate span ownerへ移し、静的checkerとは別の不変条件として共有した。allowed physical範囲の決定はcallerに委ね、動的Unicode input_lenはまだ変えていない。

Source caseは160monocase+80microのfull rowsを唯一のcrate fixtureへまとめ、従来のUnicode120期待への射影を全件比較してからtestで同じ120を抽出するようにした。width/upper/3fallback全表もrows/元file SHAを比較してwork側をmetadataへ射影。Source表現は持ち込まず観測数値だけを記録し、通常Cargoは.aidev/ACS/Java/Node非依存。runtime binの対応SHA/長はrootが再計算した。

T4のunplanned lookup1はliteral対象外projectionを実consumerとして読んだ分で、work累計2へ更新する。両task点検0、全256/25binariesと8変異で確認。暫定expectはT5に撤去する具体項目を付し、広いallow/module抑止を置かない。T5着手はT4 local commitとclean確認後に限る

## D24: EraseInputと拒否gateをSourceの操作別規則へ訂正する
F52で~~EraseInputは全nonbypass欄を消す~~というdesignの一般化を撤回した。変更済みnonbypassだけを消し、unmodifiedのホスト初期値は残す。DeleteはIO4/bypass101、EraseEOF/Fieldはbypass5/IO許可であり、文字入力の汎用gateをそのまま使わない。ACSで測れる差を規格や過去設計で上書きしない。Sourceの破断Unicode role/半scalarを残す挙動はD7の情報保持例外のまま。

## D25: full Scalarの動的入力範囲と返却容量を揃える
F17/F54のSourceはsupplementary/FFFFの値を捨てる。NativeのScalar supplementary Twoは2 UTF16 unitを消費して入力範囲を計算し、1glyphという理由で余分な入力slotを作らない。declared physical長を維持し、maxReturnで編集範囲を拡張しない。remainingが2unitならpotential4physical−actual2としてnarrow deduction2、既存ホストScalarがremaining1を超える場合はdeduction0として正の回復可能extentを保持する。halfscalarのREAD/新入力は従来の固定Capacityで拒否し、Delete/eraseによる回復を可能にする。ScalarFFFFは真正1unit/wideTwoとして数え、received WireUnitFFFFの既存filler規則は変えない。

Character上書き/挿入のReturnCapacityは、提案された意味列の最後の非Null（spaceも値）までの全UTF16 prefixと、新しいscalar自体の位置/全unitが返却unit上限に収まるかで決める。interior Nullも1unit、末尾padding Nullは除外するが、明示入力NUL自体は1unit必要なのでmaxReturn1（0unit）では拒否する。Delete/eraseは利用者が明示した除去であり、既存ホスト値がすでに上限外でも使えるよう、この理由だけで拒否しない。新入力は値/型/role/MDTの変更前に固定拒否する。境界と値の保全を同じtrial/予算で検査する。

## D26: signed insertのcursor/flagsとUnicode signの情報保持
F55/F56を根拠にinsert/overwriteの完了を一つのhold規則へまとめない。ordinary signed insertはdata末尾の空きへ入れ、full sign位置へcursorを進めてflagsを立てる。Unicode signedは両modeでfullsignの早期5、成功後のfullend再計算（signed再減算無し）というSourceの順序を保持する。ordinary overwriteのlastData保持とは別の規則である。

ただしUnicode signedの挿入でwideへ拡げたときにSourceが旧符号を捨てる挙動はD7の例外にする。旧signを提案後の新sign slotへ保持し、残るdataやField属性と一緒に全PhysicalCellの意味を壊さず計画する。Sourceが落とすことは360行のminus/Null両setupで実測済みであり、推測を理由に例外を増やさない。返却unit/physical宣言容量へ収まらない場合は変更前にReturnCapacity/範囲失敗へ閉じる。

F56でUnicode signedの上書きは旧符号を保持すると確認した。D26の情報保持例外は挿入だけに限定し、上書きはSourceと同じfull-end shiftで保持する。普通signed上書きfullsignのNUL受理とfullend+1 cursorも、文字入力全体をdata-only範囲へ閉じる一般化で消さない。Unicode fullsign早期5とは別条件である

## D27: 入力時のNLSをglyph移動から切り離して物理位置へ保持する
F58に従い~~PhysicalCellのNLSもglyphと一緒に移動/消去する~~というdesign/architectureの一般化を撤回した。入力の上書き/挿入/削除/消去ではdestination元位置のNLSを保持し、Host/意味/DBCS/Unicode/属性等のglyph内容だけを計画に沿って移す。nullingもNLSを消さない。Bufferの各destinationで元nlsを一時保持して代入へ戻すことで、独立恒久plane/cacheや公開adapterを増やさない。既存host WTD/clear/saveのNLS producer/復元規則は変えない。

SourceがNLS情報を捨てる例外ではない。逆にSourceが保つformatをnativeが消すことを防ぐ訂正であり、原典/42実測を優先する。今後のDBCS編集もこのSource規則を確認し、SOSI/Unicode roleとNLS Begin/Endを混同しない。

## D28: plainの真正表現は置換数だけでなくscalar round-tripで確かめる
~~substituted=0かつ期待byte幅なら真正~~としたT4実装条件をF59で撤回する。型付き入力ではSBCS byte/DBCS pairを同じcodecで逆変換して候補scalarと一致することも要求する。best-fit aliasで元のfullwidth等を失う場合はEncoding、Unicode入力のfallbackは全UTF16を別に保持するのでこのplain制約を流用しない。一般変換用途のcodecを変更せず、編集の情報保持方針だけを強化する。

root初回T5試験は111pass/3failで、NLS観測が12cell prefixなのに1920と比較した誤り、genuine例外の狭い手列挙、符号化がfitより早い優先順位を検出した。Source constructionのdeclared_lenも固定8から実観測値へ同期し、Source host/textのtyped位置でlossを判定する試験へ直した。best-fit誤認は追加codec逆変換で拒否する。普通Operator18をEncodingとして例外許可する案は採らない。

rootの追加unplanned lookup1はT4 character.rsのencode条件と汎用codec best-fitを実物で確認し直した分。作者T5は0、work累計3とする。上流doccheck上限は保ち、この実装/仕様訂正をT5 task点検と正式reviewへ渡す。

## D29: EraseInputを値snapshotではなく消去spanのatomic planにする
T5独立点検round1のmust1で、重複するmodified Unicode欄の宣言全体Bufferを順に戻すと先行消去が後続の未変更suffixで復活する欠陥が判明した。public GDSだけでstart2/len12とstart4/len4を作る回帰を追加し、旧実装で実際に1failを確認してから修正した。借用状態で全selected field/両端glyph/資源/homeをpreflightし、Vec<(field,Span)>へ消去対象だけを計画する。commitは対象cellへnullを適用し、未変更suffixをコピーしない。NLS位置を保持する。

round2のmust1では、欄startが受信Fourの中にあるとEraseField/Inputがlow側だけを消す左端不足が判明した。受信WDSFでFour2..6を欄start4に跨がせる回帰を追加して旧実装1failを確認し、左端glyphが宣言外へ出る場合は変更前Operator18へする。EraseEOFの既存拒否も同じ回帰で検査する。taskcheckは上限2roundに達したため追加roundを行わず、修正とred/green/変異の証跡を正式reviewへ渡す。既知指摘を放置したという意味ではない。

## D30: DBCSとUnicodeの重複指定は実在する構造境界を保って編集する

- 背景: T6の追加観測F64では、SFが受け付けるFCW82＋FCW90/91重複指定を独立したmodeとみなせない。Either＋Unicodeのwide入力はSOを失い、Only＋UnicodeのSI位置からのwide入力もSIを失う。後者はfixture mode1/pos3/op0/scalar19968/ccsid939で、beforecursor5、afterHost[14,0,0,69,65,0,0,0]、afterDBCS[SO,lead,trail,lead,trail,0,0,0]となり、正常なrunを保持しない（2JVM・2character経路一致）
- 決定: D7の情報破壊を再現しない方針を適用し、重複欄のOnlyとactiveEitherは実在SO/SIの内側の完全glyphだけを編集する。Either活性化は現在のeffective endにSOSIを計画し、文字はSOの次へ置く。Pureは現在のbounded physical extent、OpenはUnicodeのfull scalar/返却上限を併用する。実在するOnly/activeEitherのSIをUnicode入力長に合わせて自動移動する機能は導入しない。gate96/97等を先に判定し、残りの構造/fit不足は18または返却容量エラーで変更前を保持する。失敗したEither切替はcursorも旧値を保つ
- 理由 / 代替案: 通常モード単体のACS規則を維持しつつ、実測されたSOSI欠落・scalar片割れだけを防ぐ最小の局所方針。全組み合わせUnsupportedや成功noopにはしない。任意のSOSI全再構成やSI移動は変更範囲を広げ、未編集runも変えるため採らない。Unicode文字・readの既存所有範囲/返却容量の規則は変えない
- 影響: T6のprivate plannerと差分試験・製品境界文書へ反映する。requires_exit時Only cursor保持は最後の完全pair先頭で、通常欄完了はT7へfield idを渡す。原典と同じ成功とD7による意図差を別々に数え、原典例外/破損は成功試験数へ読み替えない。design/architectureの既存D7・情報保持・局所plan方針を具体化する修正であり、上流doccheck上限を超えて追加往復しない。全体60 reviewで再点検する

- D30の適用範囲の明確化（F67追加後）: 上記の「requires_exit時Only cursor保持」は**combined欄の構造保持例外**に限る。単独OnlyはF67のFA有無とinsert/overwrite別の実測に従い、insert完了でcursor=end+1となる挙動や、FA無しでSI上にcursorが止まりflag未成立となる挙動を一律に上書きしない

## D31: combined Pureのwide入力は宣言内でUnicodeの動的占有を伸ばせる

- 背景: D30の「Pureは現在のbounded physical extent」を書込全幅の固定上限と解釈すると、F69でSourceが正常に受け付ける第4wide入力を拒否してしまう。F69ではPure/Openの4入力が全宣言8桁の4完全pairとなり、情報欠落は無い
- 決定: D30のPure境界は入力開始位置の現在owner/extent検査であり、新しいwide末尾まで旧extentに固定する意味ではない。T5と同じproposed Unicode occupationを使い、全scalarが新extent・宣言cap・返却budgetに収まる場合は伸長を許す。従前の「Pureも旧extent固定」とする解釈を破棄する。Only/activeEitherの実在SOSI固定境界は、実測した破損を防ぐD30の限定例外として維持する
- 理由 / 代替案: 推測で固定長に制限せず、2JVM/2経路の連続入力測定へ合わせる。Pureに存在しないSOSI制限を導入しない。追加slotを無制限に使う方式も採らず、既存owner・Scalar・容量の契約を守る
- 影響: T6 Pure executorと連続入力試験へ反映。最終入力後のSource wrapはT7の完了seamで扱い、T6単体の完全cursor一致とは主張しない。T6のDBCS局所plannerという対象は変わらない

## D32: 編集はmetadataと実glyphを区別し、動くroleと固定NLSを混同しない

- 背景: T6実装前提の全pair/SOSI必須検査は、F71のPure正常入力後paddingとF72のSOSI無し通常Onlyを拒否した。R1の独立点検はFourのlow unit残留と、移動先の旧DBCS roleによるglyph破断を指摘した。F73ではexplicit DBCS mode無しにもinline SOSIが届く
- 決定: PureUnicodeは共有Unicode全glyph kernelを再利用し、通常Only/activeEitherのremoval ownerはmetadata start..effective_end-1、Field/Inputは先頭予約slotを除き、EOF/Deleteは実cursor/glyphから処理する。whole-glyph左右境界と実際の孤立roleを検査するが、all-Null値だけの特例や全range偶数という仮定を置かない。短いrunの片側だけを失わせる消去はD7の固定拒否として明示する。DBCS/Unicode roleは値と共に動かし、NLSだけを物理位置に固定する。Nulltailに完全なpairが収まる場合だけそのformatを復元し、単独Trailを戻さない
- 理由 / 代替案: 受信FourはmetadataのUnicode有無を問わず単一glyphであり、2桁上書きで後半を残すことを許さない。Unicode Pure/Openは既存delta置換、combined Only/activeEitherはSIを固定した内側の左詰め・完全Nullpair補充を使う。通常None欄でも実ShiftOut/Inを持つinline runはT6局所処理へ接続するが、Unicode fallbackのhost14/15だけを構造とみなさない。Sourceの旧role残留と文字の情報損失を再現しない既存D7/D28/D30を具体化する
- 影響: T6のSource直接対照124行、5CCSIDのD28拒否16行、2件のR1 red/greenとFour/role/NLS回帰へ反映。公開typed入力はT8、移動/自動完了はT7のまま。taskcheckの上限2回を守り、全体60 reviewで改めて点検する

## D33: 有効な短いEither Unicode欄の切替不足はoperator18とする

- 背景: R2の独立点検0件後、rootがSFで受理されるdeclared4/Unicode1200/Either欄の入力を点検した。現在のphysical inputは2桁のためSO＋完全glyph＋SIが入らず、activateの内部防御がInvalidFrameを返していた。公開入力予定契約のfit不足18と区別できていなかった
- 決定: 型/文字classのgate後、Either活性化に必要な4物理桁が無い場合はoperator18を返し、cells/metadata/cursor/MDTを保持する。activateの防御自体は残す。rootが実SF受信から作る回帰の初回失敗Err(InvalidFrame)を確認後、事前guardを追加した
- 理由 / 代替案: 宣言byte長と現在Unicode物理入力長は別であり、有効なhost欄を破損frame扱いしない。D30のSOSIを壊さないfit refusalを正しいdomainへ分類する最小修正
- 影響: 新規試験は22件へ増加。R2後の小修正なので独立再点検を済ませたとは主張しない。T6はtaskcheck上限2回へ達しているため3回目を起動せず、変異でguard回帰検出と全試験を確認し、全体60 reviewへこの境界を引き継ぐ。ユーザー判断・仕様変更は不要

## D34: 変異survivorを未検出のまま固定済みとせず、観測と回帰の範囲を分ける

- 背景: T6のR2後、既存25相当未満の試験ではcombined Fourの後続値shift削除・Open挿入予約幅の変更を検出できず、初期15変異でもPure delegateとWorking計上がsurviveした。末尾対称Nullだけのfixture、Four用の二重guard、単独allocation上限だけの試験が理由だった
- 決定: 実受信Four＋後続wide値/NLS固定の回帰、F63の挿入48受理＋4拒否目標、F75のPS直接seedによるOne→Two suffix保持、field bufferとnarrow codec scratchを同時保持する累積Working境界を追加する。変異前の25試験baseline成功を必須にし、不成立baselineで実行した一batchは無効として成功数から除外する
- 理由 / 代替案: 新規試験が通るだけで固定済みとは言わない。初期survivor/無効batch/最終15変異を別artifactへ記録し、最終は全15をexit101・実試験失敗・compile error無しで検出、全sourceのbyte一致復帰を照合する。F75のSource WDSF到達性は未確認なのでPS直接seedの事実だけを使い、dispatcher一致へ読み替えない
- 影響: T6の新規試験は25件、数値Source対照176行（挿入の追加52行を含む）。D28の16行とF75の4行は意図した情報保持差で別枠。R2後のD33 guardと追加試験は第三taskcheckを起動せず正式60 reviewへ渡す。既知の失敗は残さず、正式Windows/live/公開入力統合はT10へ残る

## D35: 文字受理後の離脱拒否は受理済み文字を保持してoperator結果をcommitする

- 背景: F76の12行実測で、文字commit後のmandatory/modulus離脱拒否は値/MDTを保持しcursor/errorだけ戻す。入力lexical/type拒否の旧値保持と同一のrollback規則にはできない
- 決定: T7は編集phaseと後続movement/完了phaseのoperator拒否を分ける。既存Outcome::Operatorで最終拒否を通知できるが、T5/6で受理済みの候補frameを古いframeへ戻さない。T8 InputOutcome::Rejectedは最終suboperation拒否を表し、InputApplied.appliedの更新frameを必ず使う。資源/投影/返信等DisplayErrorのErrは従来どおりtransaction全rollbackとする
- 理由 / 代替案: Sourceの実測に反する『Rejectedならすべて旧値へ戻す』という解釈を破棄する。新しい状態袋やLegacy bool互換を足さず、既存のdomain resultとfallible errorの区別で表現する
- 影響: T7 finish_character/leave guardの直接試験とT8公開統合で[A,0,B]保持/cursor2/operator20、[1,2,3]保持/operator21を検証する。design/architectureへ判定意味を明記し、上流doccheck上限を超える再往復はせずtaskcheck/正式60reviewで再点検する

## D36: 希望列 hint は live Controls にだけ置く

- 背景: DBCS上下移動で希望位置を保持する必要があるが、snapshotへ無条件追加するとACSのrestoreと異なる
- 決定: Controlsのoptional hintとして所有する。~~左右で無条件clearする~~という一般化はF99/D44で破棄し、wide caretの左右だけclearする。Tab/BackTab/public MoveTo/CUはclearする。Home/End/Newline/自動次欄/CF/IC/restoreでは保持。saveへ格納せずNativeSave v2を変えない
- 理由 / 代替案: F79/F82 の原典直読と複数観測。hintは画面セルや保存画面の状態ではなく現在の操作の文脈である。全cursor変更でclearする案は観測に反する
- 影響: T7内部移動とT8 footer/T9受信への接続で同じControls ownerを使う。原子的なErrのrollback対象には含む

## D37: 明示 exit の右寄せも glyph と各planeを一緒に移す

- 背景: F83でSourceのUnicode right-adjustが片割れ・古いUnicode roleを残すことを2回×2経路で再現した
- 決定: 右寄せの範囲・埋め文字・Null末尾判定は原典を基準にするが、payload/Host/DBCS/Unicode/属性はwhole-glyphとして移す。NLSは宛先物理位置に残す。固定SO/SIへ跨ぐ場合はD7/D30の拒否を維持する
- 理由 / 代替案: 原典に合わせてUnicode情報を失わせる案はAGENTSの情報損失例外およびD7に反する。Sourceの観測値そのものは修正せず残す
- 影響: T7の例外目標はSourceとの完全一致件数と分離し、formal reviewでglyph保全と容量の境界を確認する

## D38: Pure Unicode 右寄せの奇数幅prefixは通常spaceとwide spaceで満たす

- 背景: F83のSourceは奇数幅prefixへU3000 pairを繰り返すと末尾の既存wide glyphを分断する。D37の保全実装には有効なprefix表現が必要
- 決定: Pure Unicodeのblankfill領域が奇数幅なら先頭1セルを通常U0020、残りをU3000 pairとして埋め、既存whole glyphを右端へ保持する。zero fillもDBCSモードの原典fill選択に従う。これはnativeの表現方針で、ACSの出力として観測したという主張ではない
- 理由 / 代替案: F71/F75でPure Unicodeの通常One表現は有効。Host40を全prefixに置きblankfillを満たし、Nullの埋め残しとglyph分断を避けられる。出力容量は既存のsemantic/maxReturn判定を必ず通す
- 影響: Only/activeEitherの固定SO/SI内pair要件へ一般化しない。通常Oneはcanonical文字producerを用い、Unicode/DBCS roleを手作業で捏造しない

## D39: 保存後hintは有効な履歴だが範囲外cursorはcommitしない

- 背景: F90で大画面のhint3000が通常画面へ保存復元後も残り、非wide方向はそれを使わず保持、wide Downは40へ復帰し、wide Upだけ2920というactive geometry外の値を作ると確認した
- 決定: D36のhint保持を維持し、wide/非wideの分岐とDownのrow wrapをSourceへ合わせる。hint自体がactiveSizeを超えただけではInvalidFrameとしない。Upの計算結果がactive geometry外なら固定InvalidAddressで拒否してtransactionをrollbackする
- 理由 / 代替案: hintは保存から戻った現在の操作履歴であり不正frameではない。一方native公開cursorとprojectionはactive geometry内を不変条件とする。Sourceの範囲外値を成功としてcommitする案、非wideでもhintを適用する案は採らない
- 影響: 有効Source目標12行と範囲外4行を分離し、native save roundtrip/方向の回帰に含める。Source snapshotは製品のreaderや互換形式には取り込まない

## D40: T7の完了意図とT8のAID拒否を別時点の検証にする

- 背景: F86はAIDまで実行したSource状態を持つが、T7 helperはEnter要求まで。F93でAID側の再検証だけが拒否する4行を確定した
- 決定: T7の途中時点Aid意図とT8の最終Rejected/packet/cursorを分離し、Source最終値へ合わせるためのAID検証をT7へ複製しない。F91のCharacter最終cursor/insert-readyはT7で確定する
- 理由 / 代替案: 一か所のAID dispatcherというarchitectureを維持し、比較時点の不一致を製品不具合と誤判定しない。初回auto testのPlain setup位置不足も修正し、setup失敗を製品redと数えない
- 影響: T8にF86 scenario8 Plus/Exit4行のmandatory20/cursor2/error通知を申し送る。R1 whole-glyph左端の有効red/greenはt7-r1-mutation.jsonへ分け、setup不足の初期ログを加算しない

## D41: Unicode Dupの最終幅は既存owner内のcandidateから求める

- 背景: F94のOpen Unicodeはwide→narrow controlでextentが縮み、F84のPure Unicodeはwide controlで宣言幅へ広がる。編集前のdata.endを固定すると前者がReturnCapacity、後者が途中終了になる
- 決定: nonstructural Unicode Dupだけ既存Buffer内へbounded prospective control列を置き、同じeffective_input_len_fromで最終extentを決める。新extentより後の旧input tailはwhole-glyph末尾までNullにし、両owner外の宣言suffixは旧cellsへ戻す。固定SO/SIは従来の境界を保つ
- 理由 / 代替案: 新しいstate袋やsourceの逐次live書換えを増やさず、NLSの物理位置・返却上限・累積Work/Workingを維持する。SourceのUnicode FM片割れはD7のwhole-glyph置換へ閉じる。Openのmacro書込先はfield.start、caret進行とは区別する
- 影響: F94の直接28行/情報保持4行、F84のPure Unicode正常8行を検証。sourceが捨てる情報をnative一致目標へ追加せず、owner外の値を破棄しない

## D42: ホストerror表示による編集抑止を独立したIgnored理由にする

- 背景: F95のerror_mode編集抑止はkeyboard lock/help待ちと異なるが、初期designのInputBlockには2理由しか無かった。WECの後続WTD無しではmessage Some/Pending None/keyboard unlockedとなり到達可能
- 決定: 新規公開InputBlockへHostErrorを追加し、該当入力はIgnored(HostError)+Alarmとして現在値を維持する。Sourceの早期returnを成功文字入力として数えず、error/helpやfield_exited/footerを勝手に解除しない
- 理由 / 代替案: AwaitingHelpへ混ぜるとstatus.awaiting_help=falseなのにhelp待ちと通知し解除キーの意味も変わる。Operator番号を創作する案も採らない。公開APIは今回新設するnative語彙であり旧JS bool互換ではない
- 影響: designのInputBlockとgateを同期し、T8のgate/error/resetの回帰に含める。ユーザーの新しい製品判断は必要としない既存Source挙動の具体化である


## D43: ErrorTextを現在の命令境界内でcaptureし、start0のmandatory違反を保持する

- 背景: F96の通常受信と直接exact-arrayで短いWECの結果が異なり、Sourceは途中ESC以降のcommandまで4byte盲読する。またmandatory helperの0 sentinelはstart0を見逃す
- 決定: ErrorTextはIC/属性を除いた現在WEC所有payloadの先頭最大4byteをcopyし、不足を0で補う。先頭ESCなら旧値維持。message解除とは独立して保持し、公開Debug/savev2へ露出しない。mandatory検出はOptionの位置0も違反として扱い、SOH-PFでもhelperによるcursor/processed更新を行ってから7だけ免除する
- 理由 / 代替案: public受信経路のzero paddingとnativeのbounded transactionを一致させ、Sourceの境界外読み/例外/位置情報喪失を再現しない。Source内部API合成でstart0 sentinel衝突を測定済みだがhost到達と誤記しない
- 影響: T8公開入力、operator/Help返信、WEC capture、送信失敗rollback、数値fixture除外理由へ反映。Controls内のprivate wrapperを採る場合もnative saveのSelectedへ足さず、T9のSysreq whole-Frame復帰では現在ErrorTextを維持する（SourceはDS ownerでPS snapshot外）。新規製品の境界具体化であり旧Node互換や新しい利用者判断は追加しない


## D44: narrow左右のhint寿命とrefusal stageごとのprocessedを原典へ訂正する

- 背景: 初回T8試験でfooter128/48のnarrow左右hintが一致しなかった。D36/F82のwide観測から「左右は無条件clear」と一般化した判断が誤り。新規dispatchにも全非文字拒否をprocessed=trueとする過剰一般化があった
- 決定: F99のECLPS実bytecodeと2回×2経路の数値観測に従い、narrow左右はhintを保持し、wide左右のみclear。SOH processed footerは別途clearする。F100の実測16行と原典手順に従い、private processedは操作の実stageを保持する。Delete/Backspace/EraseEOF初期拒否、FieldExit/Plus/Minus初期拒否、Dup/FM許可拒否はfalse。EraseFieldは拒否でもtrue。文字受理後通常離脱guard拒否はfalse、文字autoEnterからAID拒否はtrue。明示完了/Dup/FMの受理後AID/guard拒否もtrue
- 理由 / 代替案: 過去のD36やT7実装よりACS原典/観測が上位。公開Accepted/Rejectedからprocessedを一律導出すると、同じoperator20でもfooter/hint寿命が異なる事実を失う。結果enumへ余分な公開互換状態を増やさずprivate stage metadataで閉じる
- 影響: T7のwide正常回帰を保持しながらnavigation narrow左右を訂正、T8 dispatcherとfixture契約へ反映。初回fixtureのhint期待は弱めず、数値Source値をそのまま使用する


## D45: AID current error32の条件をsigned/adjusted fieldへ限定する

- 背景: F101で共通requires_exit helperとACSのAID32条件が異なることを原典＋40合成観測で確定した。初期T8実装ではexplicit exit-onlyまで誤って32拒否し、新規Source契約が赤になった
- 決定: AID ownerの32条件はmodifiedかつsigned/right-zero/right-blank、未ready/未field_exited/非auto_enterへ限定する。explicit field-exit bit単独を追加しない。共通Ffw helperと入力完了側の責務は保持する
- 理由 / 代替案: 同じ「exit」という語でも判定範囲を同一視せず、Sourceの実条件を正典にする。PF/prefix AIDはcurrent検査を免除しない。Node互換や新規製品設定は追加しない
- 影響: T8 AID/40数値契約/変異のPA current検査、design/researchへ同期。初回mutの実coverage穴はzero-padding以前値/受理後projection rollbackも独立試験で補強し、無効な先頭ESC変異は実際に到達する空owned保持分岐へ差し替える


## D46: Sysreq待機WTDだけは入力と同じ累積transactionで再開する

- 背景: F102の原典/2fresh×2host入口で、WTDがSysreq解除を待ち、その間X/Enterを受理してから再開すると確定。旧「WTDはoverlayを即時対象」「全pending入力Busy」はこの事実に反するため破棄する
- 決定: private Wait/PendingへMessage/Sysreq理由を持ち、ProgressへAwaitingSystemRequestResponseを追加する。通常Message pendingと新recordは既存Busy。Sysreq pendingだけはInputBytes/Commands/Work/Working/Effectsを既存Ledgerへ累積してoverlay入力を受ける。snapshot解除前は同じArc/tapeoffset/既読WCC/partialを保持、解除後だけ同trialで旧WTDと後続commandを再開する
- 理由 / 代替案: 新入力byteを旧tapeへ連結せず、header/prelude/WCC既読/command課金や過去effectsを再実行しない。caller側の再送・別queue・別transactionで解決するとeffect重複や順序逆転を招く。Sysreq待機の試行開始後のErrは既存固定ContinuationFailedで候補全rollback、形/通常Busy preflightは既存分類を保持する
- 影響: apply/ack/inputの再開核、status/progress、予算/retained、probe exhaustiveness、T9 taskcheck/正式reviewへ反映。上流doccheck既定2roundを超えて再依頼せず、一次で誤りを確定してcoding内で規則訂正を記録する。これは旧Node互換や新ユーザー設定の追加ではない

## D47: PS inputとDS host formatのaliasを一意native ownerで表す

- 背景: F103/F104はSysreq/CF/READ/NetRestore/PS-only復帰でDS≠PSの実出力差を確定した。Frame.fieldsを無条件に共有/同期する初期構造では再現しない
- 決定: FormatTableはfields/navigation/cursor_move_inputをまとめ、HostFormatはCurrent/SysreqSnapshot/Detached(FormatTable)の三態。aliasは借用で表し、表は一度だけ所有する。openはCurrent→Snapshot、CF/SOHはresolved DS表、SF/WCC1/editor/projection metadataはcurrentPS表。NetRestore/CU/WEC/Enter senderの明示箇所だけDS同期し、PS-only復帰で必要な旧current表はDetachedへmoveする
- 理由 / 代替案: Rc/ID arena/古い本文cacheや複製表を増やさず、既存snapshot/current/必要時Detachedの実配列を一度だけcount/cloneする。READのcount/emitは同じborrowed host tableと現在physicalを使う。senderの一時Frame swapは使わない。未対応nonzero resequenceは今回拡張せず常0という既存範囲を保つ
- 影響: Frame/transaction Aux/control/write/field/reply/saved/inputのpaired ownerと予算/秘匿を同期。ErrorTextはlive Controlsのまま、native save v2へSysreq/HostFormat状態を追加しない

## D48: Sysreq復帰はcurrent geometryと実physical ownershipを守る

- 背景: F105はcurrent geometry維持・inactive G損失・growth時Source例外を確定。snapshot Frame丸ごとの置換はcurrent geometryと新visited tailを失うので撤回する
- 決定: 復帰はcurrent geometryを保ち、snapshotの全実physical prefixを戻して、その外のcurrent visited tailを保持するbounded splice。geometry縮小で外へ出たglobal metadataは実physical boundでprivateに保持、公開metadataは全宣言がactive内の欄だけ、非表示範囲はactiveへclip。active外caret/書込の拒否は緩めない
- 理由 / 代替案: Source inactive情報欠落だけをD7原則で修正し、未訪問tailをNullで捏造しない。normal snapshot→alternate currentの通常復帰はSource例外対応としてInvalidAddress/atomic rollback。CU/CUALTは先にSysreqを戻して指定target geometryをclearする限定回復で、一般復帰へ黙って拡げない
- 影響: field shapeはpublic Geometry契約を変えずprivate physical-bound核を共有。native save v2の48/12/17形式は維持し、global metadataは復元後に実在するmax(destination physical,payload active)でborrowed検査する。inactive本文を追加せず、未訪問fresh1920 ownerへinactive欄を要求するpayloadはInvalidSavedPayload。文脈依存のself-saveを架空の独立portable snapshotと称さない

## D49: retained formatの非表示宣言を現在の投影へunionする

- 背景: SysreqでPS表をoverlayに置換しても元physicalが残るので、retained original/Detached宣言を無視すると非表示値を公開し得る。rootの「公開Screen全欄mask」という発言はprobeとの混同であり、現物はnonDisplay規則だった
- 決定: currentPS/snapshot/Detachedの現在実在するnonDisplay宣言をborrowでunionし、active clipとwhole-glyph閉包をcount/emit/全publicationへ共通適用する。開始時範囲をCF後も永久保持する新履歴taint/Range袋は作らない。CFで廃止された宣言は既存契約どおり参照しない
- 理由 / 代替案: 既存nonDisplayとcurrent属性という境界を具体化し、旧NodeやUI互換のための新stateを足さない。probeの全宣言digest maskは別責務で、T10で観測側が既に受け取ったpre-Sysreq metadataを有界保持してunionする。raw getterを追加しない
- 影響: DisplayState.screen/receive/input/ackのpaired投影、全snapshot/span canary、予算境界をT9で検証。probe全欄unionの未実装をT9完了と混同しない

### F108記録訂正（既存D9自体は変更しない）

rootがSaveOwner fixture mode1をsave前true→restorefalseと説明したが、実際のsource recipeはXをseedせず、before/after_save/after_restoreは全てfalseだった。author照会後にfixture全modeを再確認して当説明を撤回し、research/metadataへ取消記録を同期した。Source数値を変更せず、この12行に存在しないmaster差をparity除外へ加算しない。D9のnative保存Master保持という一般契約は別の既存根拠に依拠し、当誤説明を根拠にしない。

## D50: 累積Workingの既定を32 MiBへ引き上げる

- 背景: F109の正常な27x132上書き130文字を同じpending Ledgerで実行すると、旧4 MiBは19文字目（zero-based18）でWorkingBytesを超える。拒否直前はWorking4,074,715、Work681,853、InputBytes33。明示128 MiBで130文字直後/Enter前はWorking27,262,747、Work4,746,897、InputBytes145だった。これはsynthetic内部カウンタでRSS/最大同時常駐量や速度の実測ではない
- 決定: DisplayLimits既定max_working_bytesを32 MiBにする。32 MiBで130文字＋Enter＋同record再開まで成功する契約を要求する。明示的小上限・0は引き続き有効で、累積counterのreset/refundや上限無視は導入しない
- 理由 / 代替案: 旧4 MiBではSource正常操作を完了できない。pending解除まで同じ予算で原子性を守るD46は維持し、測定された通常130文字を包む有限な2の冪を選んだ。任意geometry/無制限回数の成功やRSS32 MiBを保証する判断ではない
- 影響: limits既定とnative display手順の上限表を同期。T9の正常130文字・明示128 MiB・小上限rollbackを検証し、独立taskcheckで規則変更を点検する。Work/Retained等の既定は変更しない

## D51: WCCの欄MDTリセットと消去も実physical ownerを使う

- 背景: cross R1 must1はT9でglobal欄をinactiveへ保持可能にしたのに、既存reset_mdt/erase_oneがactive cellsを直接参照するpaired漏れを指摘した。rootはpublic alt→Sysreq→normal restore→Reset→WTD WCC1=64でactive1920/index3432のpanicを再現。F111でSource実plane/global欄処理も確認した
- 決定: reset_mdtのphysical MDT参照/更新、erase_oneの本文cell/MDT更新はFrame::physical/physical_mutのchecked核へ統一する。FFW/physical/masterと各WCCgroupの既存規則、active caret/write境界は変えない
- 理由 / 代替案: global metadataを捨てる/activeへ切り詰めるとD48の情報保持を壊す。inputのactive位置検査/hostflat metadataと同じ所有核を各消費へ適用する。WCCの意味や費用を再設計せず既存RWork課金も維持する
- 影響: cross対象はcontrolとT9 geometry/input回帰のtask跨ぎ。新1試験内でmodified有無×8groupsの16native組合せを確認し、Source未modified14行は別計数/情報差を区別する。oldpanic→newpass、reset/erase双方の退行変異、両OS/実機最終再確認とcross R2を実施する

## D52: Windowsの入力desktopが利用不能の間は未完検証を残し、独立領域へ進む

- 背景: ユーザーの再開許可後、Windows native起動5caseは成功したが、SCSは2runともmain-focus/native_cursor_read_failedで実操作開始前に停止。実WinAPIでthread desktop=Default/input desktop=Screen-saver/GetCursorPos false(error5)/foreground無しを確認した
- 試行: ユーザーは「あなたが解除出来るか試して。難しければ他の作業を進めて」と指示。無害な相対マウス1eventをSendInputで送る解除を試したがevents0/error5、入力先もScreen-saverのまま。資格情報の入力/ロック迂回/権限昇格/guard弱化は行っていない
- 決定: T10/AC6/正式coding-test-review-deliverを未完のまま保持し、現在のレビュー/純粋検証済み実装をcheckpoint commitしてclean化する。T10を完了と見せず、依存しない親T11 hostserverのaidev工程へ進む。ユーザーの今回の切替指示を、通常の「task全検証→完了commit→次task」の進行からこの一時退避を行う根拠とする
- 理由 / 代替案: WindowsGUI成功/skipに読み替える、要件を緩める、未確認を親へ黙って移して本workをdeliverする判断はしない。T10を再開した時点で元のguards付きSCSを実行し、成功後にT10完了commitと正式工程へ進む。hostserverは完了済みbase/ebcdic/scsに依存し、display-input deliverを前提にしない
- 影響: native-display-inputはrequirements〜tasks承認済み/coding途中のまま、parent T10-4も未チェック。新規独立workからこの保留を辿れるよう記録する。途中push無し

## D53: ロック解除後の元Windowsガード付き検証成功でT10を再開・完了する
- 背景: D52のScreen-saver/error5はユーザーの解除で解消。その後の元script3runは遮蔽/フォーカス/座標guardで停止し、診断scriptの成功も正式合格へ数えなかった
- 決定: ユーザーの新quiet宣言直後に元GUI-only wrapperを実行し、exit0/起動5/SCS4case85step/trusted input/document focus/Node無しを確認した。guard・製品codeは変更しない。T10を完了し正式工程へ進む
- 理由 / 代替案: 失敗したrunをskip/passへ変えず、実操作が成立した元scriptの成功を条件にする。既存純粋/実機検証はsource不変をhashとdiffで確認して再利用する
- 影響: Windows実操作の保留は解消。実端末UI/IME/clipboard/実印刷/host受理/Session等は依然対象外。T10/crossの上限済み点検は増やさず、追加の結果記録を正式reviewへ渡す。H1の要件checkpoint472546f後cleanから本taskを再開し、完了後も全体作業を継続する

## D54: formal review R1でglobal EraseInputのphysical consumer漏れを修正する
- 背景: 独立review must1。公開GDSでCCSID939/Only Unicode modified欄をalternate tailに作り、Sysreq→normal保存復元→Resetの後EraseInputでactive len1920/index3433のpanicを再現した。初期CCSID37/DBCS mode誤りのsetup failは除外し、有効setupの実panicを根拠にする
- 決定: 既存D48/D51のphysical保持を消費側へ一貫して適用するT11を追加。全欄消去の読取/whole-glyph/適用/MDTをchecked actualphysical核へ揃え、active-onlyカーソル/通常ナビゲーションを広げない。rootは原典/複数観測、作者は内部実装だけを担当する
- 理由 / 代替案: inactive欄のskip/切捨て、try/catchやpanic回避だけの拒否、physical全体コピーで構造を隠す方法では要件を満たさない。PS5250::processEraseInput/clearNonbypassFields/eraseField_Work原典をrootが直読し、全global modified nonbypassを実plane上で消去する責務を確認した
- 影響: review→codingを正式記録しtest/coding承認を取消。T10完了commitは維持するがAC/全workの現行判定は修正・再test/review待ち。T10/cross上限の第3回は作らず新規修正T11の独立点検と正式R2 reviewを行う。追加探索はrootの新consumer横断1episodeを数え、work累計37

## D55: global計画をactive専用の現欄bufferへ渡さない
- 背景: T11 R1は、共通消去計画のphysical化により通常EraseField/Eofでもactive開始・inactive跨ぎのplanができると指摘した。rootの有効Four跨ぎ回帰でplan.end1922/active buffer1920のslice panicを再現した
- 決定: 現欄消去は宣言末尾をchecked加算してactive buffer内であることを計画前に検査し、外なら固定InvalidAddress/元状態保持とする。全欄消去だけはglobal physical計画/適用を使う。各消去経路の所有境界を明示する
- 理由 / 代替案: active-onlyの操作を黙ってinactiveまで編集可能に広げない。切り詰めてFourを破断しない。global消去の読取核は共有しつつ、buffer適用側が所有範囲を保証する。これはnative操作/安全契約で、ACSの同じ範囲外現欄操作の成功を測定したという主張ではない
- 影響: T11内でField/Eof両方のErr/全glyph保持とInput成功を同一回帰で検査。公開4mode補強の初回はinactive cursor保存の既知InvalidAddressを踏んだsetupだったため、Sysreq前にpublic MoveToでactiveへ戻して有効化し、正常4mode成功を確認。初期setupを製品の新欠陥や意味破損検出へ数えない。追加lookupは作者1/root1をT11で数え、work累計38

## D56: 入力workの正式着地と実装規模を他workから分離する
- 背景: 全11taskをlocal commit済み、正式test R2は477+476=953 OS実行/失敗0/skip0、正式review通算must1を修正しR2未解消0。中断中に独立H0/H1のcommitが同じbranchへ入っている
- 決定: 通常deliverとして本workと親T10-4を同期し、既存task commitを保持して最終工程記録をlocal commitする。実装規模は3da87a9→1713dc8の本work製品124pathを選び、同pathの3da87a9→8e295f3を計測する。124files/710260insert/476delete（binary16、行数の大半は合成数値fixture）で.aidevと独立H0/H1を除外する
- 理由 / 代替案: task commitはaidev内で実施しており、defaultへの既着地とは見なさない。remote/別local default/外部tracker/backlogが存在しないためその比較/PR/消込は行えない。人間PRレビューは未実施。親が統合時に本workの実装規模を二重計上しないよう参照で渡す
- 影響: 親T10-4は完了、親T10/全移行は未完。次は要件承認済みH1のresearchへ戻る。途中push無し。approve reviewの条項registry警告は移行元の適用条項paired-artifact-syncとprotocol予約agentsをlocal registryが持たないためで、架空の新条項を作らず履歴タグを保持する。verify --strict自体はexit0/OK
