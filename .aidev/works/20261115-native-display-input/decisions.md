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
