# 仕様: native表示datastream・有界な状態適用

## 概要
完全なGDS recordを受け、private物理frameとcontrolを更新するpure Rust層を追加する。公開は既存Screenの秘匿境界を使う。4桁Unicodeと保持欄の実測に合わせ既存modelを見直し、旧Node型/保存形式のadapterを持たない。正常なmessage待ちだけはprefixをcommitして協調的に中断し、通常の失敗は試行区間をatomicに戻す。

## 設計方針
D3–D7に従う。wireのRecordは意味検証済みと見なさず、この層でGDSと命令を検査する。意味charからwire状態を逆算せず、private physical host byte/NLS/Unicode wire overlayを更新の真実にする。公開Screenは派生immutable値で、private stateの別名やraw getterを足さない。READの完全返却/Session/新UIは後続。

## 対象範囲
既存screenのmodel/field/reference/search/validationとpaired testsを変更し、新規datastream module（error/limits/frame/projection/commands/write/field/text/saved/apply等）を追加する。通常native tests/data、検証用のbounded probe、公開手順/親T10/引継ぎを更新する。HTTP/GUIの新入口は作らない。

## 依拠する既存の事実
- research F1–F6: DS5250 command/orderとWCC、PS→DS EOR順、CFR欠落のbytecode照合。ACS表現は写さず数値/手順だけを使う
- F7/F8/D2: actual GDS73/891byte受信とFFT2/HACL57。古いlocal1欄はhost表示証拠から除外済み
- F9/F10/F19: 保存はprivate object形式で、復元対象subset/SBA効果/末尾READの差がある
- F11–F15/D3/D4: Unicode WDSFと4桁scalar、既存欄FFWだけの更新/旧長保持、作成規則と保持shapeの差、MDT有無のmatrix
- F16/F17: WECのackは42だけpendingを戻し、ICを保持。後続WTDは実際に確認待ちとなる
- F18: normal初期24×80、alternateは構成model2/5に応じ24×80/27×132
- F19/F20: 保存control/SBA subsetと、Unicode幅の全65536unit×3CCSIDの二経路/二JVM差0。canonicalのwide54089unit/118rangesを数値で固定する
- internal-anchors F1–F8: wire/GDS/byte reader、private Screen、owner codec、既存limits。現在命令適用/更新/saveの実体は無い

## インターフェース / データ構造
### 画面spanと保持shape
- `Columns`をOne/Two/Fourとし`count()->usize`を持たせる。4桁はUnicode補助文字の物理占有であり、文字列にsurrogate/余分なspaceを足さない。Glyphは1 scalar、後続`count-1`桁はTrail。最終plane端を跨ぐspanは拒否し、行跨ぎは可
- spanのどこかがhiddenなら全桁をBlankへ閉じる。snapshot/text/searchは同じwalker。検索endはlead+count。row_textはlead側のrowだけにscalarを出す。constructor形検査はforwardな残Trail数で検査する
- model Workは`3n+2f+hidden欄長合計+2×wide spanの桁数合計`。snapshotは従来`2n+f`。wideはTwo/Four。shape/費用/Debug/検索/文字formの全consumerと試験を同taskで変更する
- FieldSpecの`validate_shape(geometry)`は正の宣言len/checked範囲と正のinput_len<=len、型の表現整合（To0、Unicode明示ccsid0、独立max_return_bytesのSome0等）を検査する。保持stateを新規作成時のsigned/DBCS長さ等で拒否しない。`validate_for_creation`は従来270目標の新規作成規則を持ち、datastreamの新欄作成が呼ぶ
- Screen constructorはshapeを使い、Toの現在standard-list数上限を要求しない。forward progressが未存在のtargetを実際に参照した場合はboundedなInvalidFieldを返す。targetが存在してbypassの場合のfallbackと、previousの有限比較は維持する
- 静的CharacterFormのUnicodeはOne/Two/Four。Only/PureではTwo/Fourを要求し、全formで入力spanが現在のinput_len内に収まることを検査（D20）。宣言lenは秘匿範囲と保存metadataへ残す。Dbcs formは引き続き2桁、Sbcsは1桁。意味文字とencoding/物理占有を混同しない。max_return_bytesの全欄返却検査は後続READへ残す

- UnicodeFieldはCCSIDだけ、max_return_bytesはFieldSpecの独立した返却上限で、旧配置のaccessorは持たない（D19）。private fieldの現在入力範囲は翻訳値から同じBudgetで導き、公開FieldSpec.input_lenへ写す。秘匿は宣言len全域、eraseの範囲は操作開始時の現在入力範囲とする（D20）

### 公開入口と所有
- `DisplayConfig { ccsid:u32, alternate:ScreenSize }`。初期normalは24×80、alternateは申告modelの24×80/27×132。新規nativeはFullUnicode有効のcanonical経路を使い、表示変換を確認済みの37/273/930/939/1399を受理する。その他はconstructorで安全に拒否し、未検証aliasへ同等性を広げない（D21）
- `DisplayLimits { screen:ScreenLimits, max_input_bytes, max_commands, max_field_controls, max_effects, max_saved_bytes, max_retained_bytes, max_working_bytes }`。構築時に値を固定し、途中で拡大しない。既定はinput65535、commands4096、field-controls128/欄、effects4096、saved60000、retained2MiB、working4MiB。Workはscreen.max_workの同一累積counterを共有する。0も有効
- `DisplayState::new(config,limits) -> Result<Self,DisplayError>`、`apply_record(&mut self, bytes:&[u8]) -> Result<Applied,DisplayError>`、`acknowledge_message(&mut self) -> Result<Applied,DisplayError>`、`screen(&self,&ScreenLimits)->Result<Screen,DisplayError>`
- `Applied`はowned Screen、owned effects、`Progress::{Complete,AwaitingMessageAck}`を持つ。Debugは件数/種別だけ。Screenのprivate rawは外へ出せない
- `Effect`はSave/Cancel等の`SendRecord(Bytes)`、`ReadRequest(ReadKind)`、Alarm、MessageWaiting(bool)等。Bytesは既存ownerの明示wire用owned値でDebugは長さだけ。READ requestに本文/資格情報を持たせず、完全返却byte生成を実装済みとしない
- ReadKindはcommand即時72/83、screen62/64/66/68/6A/6C、GDS即時6/7等を区別する。pending read42/52/82とimplicit invite6/7/9はcontrolに区別して保持する

### Private frameと投影
- Frameはgeometry、物理cell列、定義順のfield metadata、row1col0 default attributeとcontrolを所有する。物理cellはhost byte、attribute marker、NLS begin/end、必要なUnicode wire-unit overlay/role、現在の翻訳済み値を型で分ける。Frameのdirty半開区間を実際の書込/翻訳タイミングで更新し、一律全frameの再翻訳で未変更セルを変えない（D23）。Unicode overlayのu16は真正なwire単位で、公開String/JS互換値ではない
- Unicode占有はF20のfm=null/default accented=falseで観測したcanonical unit-width kernelを用い、scalarのUTF16 unit幅を合計する。一般Unicode幅やbyte長から推測しない。SBCS GUIの任意FontMetricsモードは未確認で後続UIへ残す
- partial overwriteに必要なhost fallbackとUnicode overlayを失わない。semantic Screenからhost bytesを逆算しない。未知文字はrawを保持しreplacement scalarで表せる。完全なphysical pair二組のsurrogateだけを1 scalar・Four spanとし、孤立unitはrawを保ったreplacement scalar・観測した占有で表す。部分上書きでrole/翻訳値の対応が崩れたcellはOneへ分けて隣の独立した値をTrailへ捨てない（D25）
- Frameに常駐のScreen cacheは持たず、apply結果/query時に共通projection walkerでScreenを作る。projectionは一度countしてinput/UTF8/raw/fieldsとWorkを検査し、emit Workも予約してからVecを作る。constructorへ渡す間のFrameはimmutableで同じwalkerを再利用する
- public Screen::newはfresh budgetを作る既存入口、crate内の構築coreは渡された同一Screen Budgetを使えるようにする。別のunchecked public constructorや互換wrapperを作らない。projection前走査は上限checkだけを行いText等を二重課金せず、実走査Workはすべて課金する

### Byte費用の定義
retained/workingはRSSではなく、次の論理owned量を制御する。allocator余白/control block内部量は含めず、個数上限で別に有限化する。可変frame cell/field/message配列は長さが明示されたowned sliceとして扱い、論理lenを超える予備capacityを保持しない。

- `R(state) = size_of::<DisplayState>() + (n+v)*size_of::<PhysicalCell>() + f*size_of::<FrameField>() + m*size_of::<PhysicalCell>() + t + p`。n/fはactive frame配列長、vは実inactive配列長、mは保存message領域長、tはprivate continuation tape長、pは保留partial response body長。固定header/Option/controlはDisplayState内のsize_ofに一度だけ含む。private shared tapeは同一owner中1回だけ数える
- 保持上限は構築/各正常commitの前に`R(new_state)`を検査する。以前のcallerが所有するApplied/Screen/入力sliceはstate retainedへ足さず、現在の呼出しで新しく作る分はworkingへ含める
- Working counterは試行区間の開始時に`R(original_state)`で始め、各新しいallocation/owned固定header予約を**単調加算**する。drop/moveで差し引かない。scratchは固定state headerとn/v/f/m配列を加算し、immutable tapeを共有cloneするだけならtを再加算しない。新しいtapeを複写する場合はそのtを加算する
- projection/Applied予約は`size_of::<Applied>() + n*size_of::<CellSpec>() + f*size_of::<FieldSpec>() + n*size_of::<bool>()`。Applied内のScreen headerを二重計上しない。この予約がcells/fields/hidden配列を一括で賄い、constructor内で同じallocationを再課金しない。Work走査は別にすべて課金する
- effects配列の新規確保は要素数×size_of::<Effect>()、各SendRecordや保存writer temporaryはそのowned byte長を加算する。GDS wrappingで別bufferを作るならpayloadとrecord双方を加算する。moveだけの所有移転や同じbufferの返却で再課金しない
- resize/appendなど既存配列を置換する時は、新配列の全長を確保前に加算する。古い配列は既に開始量/前予約に入っており、解放してもWorkingを返さない。全add/productはchecked。上限ちょうど/一つ不足/共有tapeの再開/元とscratchと結果が同時所有されるケースを境界試験する
- continuationは元区間のcounterを保持する。再開時のscratch/projection等の新費用をそこへ加算し、途中の正常commitでもresetしない。純粋なscreen queryはdecoderを進めず、stateの上限とcaller ScreenLimitsの各minを使う別の有界callとする

## 振る舞いの詳細
### GDSとtransaction
- 入力byte数を検査してから既存parse_recordへ渡す。LL/type/可変header不正は固定MalformedRecord。共有noalloc GDS coreを使い、既存WireErrorの動的messageを生成/転記しない（D14）
- NOOP/startup recordは表示命令として解釈しない。startupの通信確立/診断は後続Sessionの責務。output-only2/restore5は有限scanで最初のESCへ進み、無ければ不正。invite1/3、read-MDT9、即時6/7、cancel10、message-light11/12のcontrol効果を原典順で適用する
- 各試行区間で元frame/controlを借用preflightし、working allocationを予約してscratchをcloneする。callback/I/O無しに命令を適用し、shape/投影/全予算確認後にcommit。通常errorはscratch/effectsを破棄し元stateを変えない
- 未対応command/order/FCWは具体的なUnsupportedFeatureを返す。unknownを通常text/空画面/成功へ変えない。ACSがunknownをskipする箇所も対応外として明示し、全面同等と呼ばない

### 対応command/orderと後続境界
| 群 | 今回の処理 | 後続/未実装 |
|---|---|---|
| CU40/CUALT20/CF50 | geometry/row1default/欄/keyboard/IC/MC/SOH/read stateを原典順で更新。CUALT operand0のみ。保持global navigationは欄から導出しない | ENPTUI構築物の寿命 |
| WTD11 | WCC1→order/データ→WCC2前処理、record終端でWCC2/投影→unlock | 完全keyboard dispatcher |
| SOH01/RA02/EA03/TD10/SBA11/WEA12/IC13/MC14/SF1D | checked長さ/座標/展開/欄/属性/NLS。RAはinclusive・逆向き拒否。EAの次位置、TD内ESCとattribute値も原典どおり解釈 | DBCS legacy grid特殊列は明示未対応 |
| SF controls | raw FFW、DBCS82系、progress88、Unicode90..93、self-check B1のmetadataを適用。既存exact startはFFWだけ更新、定義順の後方欄reuseはFFWも保持し、両方とも旧長を保持。新規作成規則と順を分ける | resequence/transparent/wordwrap/continued/HiLight/pointer等は特定してUnsupported。旧modelにcontinued metadataがあることをDS対応済みとしない |
| WDSF15 | major長/ID D9/sub54・CCSID based flags40のUnicode text（13488/17584/1200） | flags80の既存欄/continued編集、GUI/window/選択/scrollbar/grid/PMB全体 |
| WEC21/22 | error mode、保存領域、error text/IC、read退避、ackと後続WTD待ち | 利用者向けReset/Help/Fキーの結線 |
| ROLL23 | 指定領域の物理状態を方向に応じ移動。vacated部分を独自に0へ埋めない | GUI/gridの別plane |
| read42/52/82・即時72/83・screen62/64/66/68/6A/6C | pending/latch/controlまたは型付きReadRequestを保持/発行 | 全返却byte・MDT返却・自己検算/mandatory入力完了・printer等との結線 |
| SAVE02/partial03、RESTORE12/13 | 下記native bounded payload、選択されたstateと領域を復元、別command末尾を保持 | host echoの実操作相互運用、ACS/Node object reader |
| WSF F3 | D9 query70/71/72を識別し対応するrequest/controlを保持 | 実capability replyの全生成/交渉はSessionへ |
| HTML DDS F4/未知command等 | 明示Unsupported、atomic rollback | HTML DDSとその他拡張 |

CFW対応外を受けた実機/合成入力が見つかったら、黙って範囲を広げずrootが原典を確認して追加task/decisionへ反映する。親T10はこのwork後も未完了。

### 欄と属性
SFはattribute位置+1を開始とする。SBA(1,0)の特別経路はrow1col0 defaultを使いstart0欄を表せる。属性はmarkerとeffective属性を分け、後続markerまたはplane末尾まで伝播する。SBCS低位controlの表示mappingと先頭07の限定情報保持例外はF28/D13、run末尾のmoduloと越境拒否はF29/D14に従う。hidden色保持の既存例外は維持する。

新規欄は作成規則と範囲を検査する。既存同一startはFFWだけを更新する。定義順の後方既存欄reuseはFFWも更新しない。いずれも新長/FCWで再作成せず旧長を保持する（F25でF14の広い表現を具体化）。FieldSpec.attributeは実欄startのcurrent effective物理属性へ同期し、incoming attrや旧hiddenを無条件に保持しない。未解決progress先も保持可能とし、参照時に安全に失敗できる。clearの独立state寿命をF18/D4のraw field有無から推測しない。

### WCCとmessage待ち
WCC1の8群はMDT有無双方の観測を使う。MDT bit0800を取り違えず、reset対象のbypass差とclear対象を原典どおりに分ける。WCC2はmask4Fとcursor/IC/MC、alarm/msg light/unlockを集約し、PS相当の投影後にDS相当のunlockを確定する。read latchのrecordごとの寿命を一律resetしない。

messageが有る状態でWTDが到達すると、失敗ではなく有効prefixをcommitしてAwaitingMessageAckを返す。残りrecordは上限内のprivate immutable owned tapeとoffset/contextで一つだけ保持する。保留中の新recordはBusyでstate不変。

ackは保存されたmessage領域/controlをF16どおりに戻し、pending readは42だけ復帰し、message中のIC cursorは戻さない。continuationがあればheader preludeを再実行せず残りを再開する。ack呼出しはmessage復元とcontinuation再開を一つのscratch試行区間として行う。Truncated/Limit/Unsupported等で失敗したら、message表示・保存領域・ack待ちflag・tape/offset/context・累積counterのすべてを**ack呼出し直前**へ戻す。ackだけをcommitしない。再試行しても限度値/入力が同じなら同じ失敗となり進まないため、自動retryせずcallerは失敗したcontinuationのstateを破棄してSessionを閉じる契約とする。Busy/NotAwaitingMessageはこのfatal continuation失敗とは区別する。元のrecord全体のrollbackを保証するのは最初の正常suspend前までで、正常suspend prefix commitと混同しない。

continuationは元試行の累積input/command/effects/Workと同じlimitsを保持し、ackで予算をresetしない。複数回の正常suspendも累積上限内。保留tape/本文/元frameをDebugへ出さない。

### Native保存
native magic/version/宣言byte長を持つ一つのbinary形式とし、現在versionだけを受理する。D31のBE header48/cell12/field17の固定式を用い、CCSID一致と復元先configが扱えるgeometry（生成元alternate identityは識別しない）と全reserved/enumをpreflightする。旧Java/Node型やJSON fallbackは無い。writerはサイズcount→emit、readerは入力/宣言長/geometry/field数/overlay/span/enum値/保存領域を確保前検査する。無制限inflate/deserializeや外部command実行をしない。

保存するのは、予算付きsnapshot専用cloneのactual dirtyだけを解決して属性finalizeしたphysical領域、欄/独立navigation、geometry、row1default、cursor/home/insert/lock/pending read/aid/SOH/IC等の選択subset。liveのFrame/control/dirtyは保存のために変えない。messageをclearしてから保存する。RuntimeControlsを丸ごとserializeせず、MC/last-read-CC/read-latch/msg light等の現在contextは保存対象にしない。full restoreはwrite address0、partialは最後の保存rowの書込末尾（F19では91）とし、元SBAを復元しない。

partialはF56の個別guardで選択し、guard外はfull保存へfallbackする。採用時のwidthはoperand+6、各row-strided flat spanがplane内なら行を跨ぐ形も受理し、col+width<=colsという追加制約を作らない。保存field tableはgeometry全体のmetadata、復元する物理領域は明示範囲。geometry差で領域外をNullへ捨てず、active/inactiveのflat内容を保持してsaved領域を重ねる。inactiveはruntimeで非保存、公開はactiveだけ。dirtyはphysical capacity内のactual区間を扱い、restoreではcurrent actual dirtyをtrial内で解決してからsnapshotを重ねる（D33/D34）。global field metadata decode後、F61/D35の定義順marker/MDT/Only-Pure等の初期化と終端default補充を行う。このoperationはpartial物理領域外にも届く。field/controlのshape検査は作成規則ではなく保持規則を使う。

~~Save/CancelのSendRecordを一律CLIENT_FLAG2で構築する~~という表現をD15/F33で訂正し、SaveはCLIENT_FLAG2、Cancelはflag2=0を既存GDS builderへ明示し、Telnet escape/EORは既存wire callerに一度だけ任せる。RESTORE12/13はnative frame長だけを消費し、その後のREAD等を別commandとして残す（D6の限定情報保持例外）。保存opaque bytesをHTTP/ログ/公開Screenへ混ぜない。partial slotは最後の1つをEORへ遅延し、置換/再開copyも同じ単調Workingへ課金する。Sourceが失うmessage Unicode/保存末尾Unicode/row1defaultはF54/F57で裏づけたD30/D32の情報保持例外とする。

## ドメイン固有の考慮
原典はrootが開き、実測は複数回/別経路で確認する。vendor code/comment/object bytesをリポジトリへ移さず、numericだけをテスト目標へ切り出す。4桁/欄更新の新事実を過去の設計より優先する。保存済みJS型に戻すことで構造差を隠さない。

## エラー処理 / 異常系
奇数byteのUTF16本文は余りを捨てて受理せず固定typed失敗にする（F44/D24）。短WECの正当な本文をunused errortextの4byte先読みのために拒否しない（F40/D22）。

固定分類MalformedRecord/Truncated/InvalidAddress/InvalidOrder/InvalidField/UnsupportedFeature/InvalidSavedPayload/Busy/NotAwaitingMessage/Encoding/Limit等。offset/resource/limit/senseの安全metadataのみ、本文/raw/UTF16値/host message/query/動的cause文字列を持たない。ACS ArrayIndexOutOfBounds等をRust panicや部分公開にしない。通常errorは試行区間不変、suspendは正常状態として扱う。startup/host-negative等の通信処理を表示成功へ偽装しない。

## 受け入れ基準との対応
- AC1: 入力はresearch F1/F4/F9/F11/内部アンカー。対応表/Unsupported型/native保存一形式を実装し、旧shape reader無しをコード/通常試験で確認
- AC2: 入力は572基本/256 MDT/60 text/5 field-update/8 sizeのACS数値とF13別経路。4桁・欄更新・private projectionを直接native試験と比較する
- AC3: 入力は4save/4expanded-control/6message/1blocking、WCC複合列と原典のstate subset。normal/read intent/suspend/ack/保存の境界を検証し、全READ送信やhost echoを合格に含めない
- AC4: 入力はnative直接のcut/不正長/overlap/unknown/過大/限界/隠し/Debug/continuation累積予算。全確保前検査・失敗区間不変・四桁closureを変異も含め検証
- AC5: 入力はF7のRAM proxyで受信した匿名GDS。実装後に同じ受信をnativeへRAM経由で渡し、ACSとのgeometry/FFT/安全な派生digest等を比較しpayloadを保存しない。初期local欄だけでは合格にしない
- AC6: 入力は既存workspaceとnative scripts。両OS build/test/examples/compiled Nodeなしと必要GUI回帰、公開docs/親T10の残り/Session・READ・GUI拡張への具体引継ぎを確認
