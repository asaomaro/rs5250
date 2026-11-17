# 仕様: native command / program / service-program / PCML

## 概要

pureな要求/返答・値・記述処理を`program`へ置き、任意client featureの`CommandClient`だけが認証済みConnectionを消費して通信する。command定義/CL構築、service-program、QMHRCVM、PCMLは同じ通常program ownerを利用する。既存Nodeの型/API/値表現は持ち込まない。

## 設計方針

原典のbyte配置・相関・RLE・ABIはresearchの数値表と実機構造で固定する。返却のraw所有とtyped解釈を分け、未知尾部/field、宣言容量と実長、host拒否とtransport完了不明を保持する。generic public raw socket/exchange APIは追加しない。

XMLはlock済みquick-xml0.42.0/default-features=[]のUTF8 slice Readerを用いる。汎用DOM/正規表現parserやJava runtimeを追加しない。native側で構造・参照・量・値を検査する。ACSのclasspath/外部DTD/resource探索を製品へ移さない。

## 対象範囲

- `crates/hostserver/src/program/{mod,error,limits,names,rle,wire,messages,values,service,xml,definition,cl,message_queue,pcml}.rs`（大きいPCMLは下位moduleへ分割可）
- `crates/hostserver/src/client/{connection,bootstrap,command,error,mod}.rs`、lib.rs/Cargo.toml
- `crates/ebcdic/src/strict.rs`とlib.rs、意味ある通常回帰/数値fixture
- hostserver tests/examples、README/AGENTS/公開reference、当workと親T4台帳

## 依拠する既存の事実

- research A1..A4: wireのSecretBytesとrange view、client FramedConnection/Exchangeの単独所有と取消close/期限。Connectionは認証済みだがVRMを保存せず業務入口も無い
- research F1..F9/N1..N3/N5/L8/L10: command属性は通常counter1、1001/8001・1002/8002・1003/8003/9003。RLEとmessage optionのDS条件、出力と診断で異なるcount、26fieldのCP1107
- research F10/F18/L6: QZRUCLSPと4byte値渡し、7prefix、整数wire3/8byte戻り、無害な実機getterの3経路
- research F11/F15/F16/F21/L1..L7: 定義の2回取得・CL引用規則、非program queue QMHRCVM/RCVM0200、QTEMPの隔離と明示cleanup
- research F12..F14/F19/F20/N4/N6/N7: PCML grammarと型/参照/VRM、raw decimal63桁とPCML31桁、literal count0/ref0の違い
- research A5/A8..A10/P1: 既存text APIは置換/NEL/BOM変換を含み、program値用のstrict ownerではない。quick-xml0.42はQName/Text/attributeがstr、内部tag copyは消去保証外
- requirements D4訂正: message受信はQMHRCVMの非program queue。QMHRCVPMの追加は要求しない。requirements doccheck R2後の訂正差分は上限fallbackを記録済みであり、このdesign独立点検でも照合する

## インターフェース / データ構造

### pure所有とエラー

`program`を新規公開moduleとする。全errorは固定enum/codeのみ、入力値・host名・object名・message本文・XML・外部error sourceをDebug/Displayへ出さない。可変長の要求/返信/文字/decimal/XML/init/raw messageはSecretBytesまたはzeroizing owner、明示borrowでのみ取り出す。自動Serialize無し。文書内のsignatureは契約を示し、具体的なmodule分割/補助型名はarchitectureで確定する。

`ProgramLimits`の既定/上限を同値にする: 1frame16MiB、1引数入出力/展開8MiB、呼出しの全引数/展開/診断合計16MiB、引数255、message256、message field64、XML1MiB/node8192/depth32/attribute64/展開値総量4MiB、配列総要素65536、参照辺32768、CL最終UTF16 unit32702。全乗算/加算をcheckedにし、予約前に予算を消費する。低いcaller上限は可、高くする入口は作らない。これらはhost規格ではなくnativeの予算である。H1の64frame/32MiB会話予算も引き続き適用する。

`ObjectName`はASCII大文字のA-Z/$/#/@で始まり、後続は同じ集合+数字/_、1..10byte。trim/暗黙uppercase/切詰め無し。`Library`はName/LibraryList/Current、`QualifiedObject`はlibrary+name。program/service/commandを表す用途型で混用を防ぐ。procedureは明示CCSID・NUL無し・encode後1..255byte、末尾NULを付ける。未知/未対応CCSID・置換・overflowは通信前に拒否する。

`HostCapabilities { version:u32, data_stream_level:u16, job_ccsid:u32 }`は認証/属性reply由来。unknownを新しい版として補完しない。raw VRMの比較は原典のsigned条件を個別に記す。通常programの255条件は>=0x70100、それ以前35、一般serviceは>0x70200で248、それ以前7。8以上のservice引数は全reference。

### 引数と値

`Parameter`はInput(SecretBytes)/Output(非zero容量)/InputOutput{input,output_capacity}/Nullをenumで区別する。Input空は可、output長0はOutputへ隠さず拒否する。pass modeはReference/Value32でservice用の別情報として持つ。Value32は入力のみ・ちょうど4byte。通常programでValue32指定は無意味なので受け付けない。nullはDS>=6のみ受理し、Source旧DSのnull→通常input fallbackはunsupportedとする。呼出し前に全引数を検査する。

`ValueType`はRawBytes、固定byte長Text(CCSID/padding明示)、I16/I32/I64/U16/U32/U64、Packed/Zoned{digits1..63,scale<=digits}、F32Bits/F64Bits。Decimalは符号・10進digit列・scaleを消去所有し、f64を経由せず正確に桁/scaleを検査する。整数はBE、floatはIEEE raw bits（NaN payloadも保持する。research N6のACS情報正規化との差を明示）。decimal encodeの正F/負D、decode正A/C/E/F・負B/Dは原典どおり。raw replyを保持するので数値として正規化した結果だけでbyte表現を置き換えない。

strict textはprogram値を対象に新規入口をebcdicへ置く。UTF8/UTF16は不正列/奇数長/不正surrogateを拒否、BOMを本文として扱い、NELを変換しない。SBCS/mixed/pure DBCSは不完全shift/pair・未定義pair・置換を拒否する。encodeは置換0かつ元Unicodeとの往復一致を検査し、best-fitを黙認しない。decode後に元byteのcanonical encode一致は要求しない（余分な合法shiftなどのraw表現はCallReplyが保持する）。固定Textは明示paddingと完全な文字境界を守り切詰め無し。ebcdic APIはcaller出力sliceへcount/emitでき、hostserverの予算と消去ownerを使う。既存text変換の契約は変えない。

### wire / 返信

属性requestはclientCCSID13488、version1、予約u16=0、明示NLV4桁（既定2924）。未知の予約fieldを別能力の指定と推測しない。replyはminimum36/template16、数値fieldを読んで全rawと未知tailを保持する。~~RC!=0はhost拒否。~~ 後続の実ACS/実機確認（子01 D13）により、属性RC256/260/261/262/263/264は警告として継続可能と訂正した。raw RCと警告分類を保持し、これ以外の非zeroを成功へ補完しない。jobCCSIDの対応可否を検査する。

message optionはAll/None/Lastのtyped enumを0/1/2に対応させ、research F6のDS変換を適用する。command textはDS>=10でUTF16BE(CCSID1200)・CP1104、それ以前はstrict jobCCSID・CP1101。program名/libraryはjobCCSIDの10byte空白詰め。引数要求は原典のCP1103/usage/zero省略/RLEを使用し、選んだwire形式を後から変えない。

RLEはcount passで展開総量と構造を確認してから、正確な領域へemitする。escape不完備・repeat不完備・整数overflowは拒否する。圧縮はpair>=5/最大65535、ESC二重化、1024閾値、短くなる場合だけを原典に合わせる。初回にmax長まで一時plain copyを増やさず、入力+仮想zero suffixからcount/emitする。

`CallReply`はRC・reply ID・全raw・出力record range/usage/宣言長・展開owner・全message・未知tailを持つ。成功programのcountは出力record数、失敗program/commandはmessage数として種別ごとに検査する。要求された出力引数へ順に対応付け、input-onlyの出力を捏造しない。通常command/programは原典どおり1要求1terminal frameを期待し、frame内の複数recordを収集する。未規定の継続frameを結合しない。次操作で余分な古い相関/異なるreplyを受けた場合もH1のclose規則で拒否する。非圧縮body<=宣言長を検査してzero suffixを論理保持/明示展開する。圧縮は宣言長に関係なく実展開長を予算内で保持し、要求容量/宣言/実長の不一致をmetadataとして残す（N5）。typed decoderは必要幅の不一致を明示エラーにする。未知usage/CPを暗黙既定にせずraw+Unsupportedを返す。構造破損とhost拒否を分ける。

診断は旧固定、CP1106、CP1107を扱う。CP1106はtextCCSID u32/substitutionCCSID u32/severity u16+7可変field。CP1107は26個のu32長付きfield（research F7/L10）で、job/user/date等もraw rangeを保持し自動公開しない。旧固定の位置はresearch F7の原典へ戻る。payloadをStringへ一括変換しない。既知fieldの幅/範囲を検査し、追加field/tailは予算内で保存して未知を明示する。未知CPは既知message型に偽装せず保持する。

### client / 期限と所有

`Connection`へ認証属性由来versionを保持するgetterを追加し、Debugに出さない。crate内だけの所有分解を追加する。`CommandClient::open(Connection, CommandOptions)`はCommand serviceかを検査し、同じFramedConnectionで通常counterを消費して属性交換する。新socket/認証/portmapを作らず、失敗時は所有streamを閉じる。CommandClientはnonCloneで内部streamを公開しない。

公開async操作は`run_command`、`call_program`、`call_service`、`retrieve_definition`、`run_defined`、`receive_message`、`execute_pcml`、`close`。全て`&mut self`（closeはconsume）で会話を直列化する。phaseはCommandAttributes/Command/Program/Definition/MessageQueue/Pcmlを追加し、固定ClientErrorへ接続する。正常host拒否はtyped replyで返し、会話を再利用できる。malformed/限度超過/未知conversation/期限超過/取消はcloseする。

operation全体に単一absolute deadlineを作り、encode/compile前後・各await・decode/typed展開後に確認する。definitionのsize/fullやPCML/serviceの内部呼出しで期限を作り直さない。全入力の意味検査/予算予約はbeginより前。送信を試したらPossiblySent、host reply確定時はCompletedHostを結果metadataとして区別する。timeout/cancelでhost完了を推測せず、auto retry/reconnect無し。Exchangeのsend/next_frame futureがdropした場合のcloseを維持する。

host replyを受け取ってからの型解釈失敗はraw CallReplyを取り出せる`DecodedCall { reply, value_result }`で表す。wire破損/総予算超過はrawの自動露出無しに固定errorとclose。PCMLの値公開は全出力の検査後に一括し、途中までの値を成功として返さない。期限が過ぎたdecodeはdeadline errorでcloseし、成功へ変えない。

### service-program consumer

QZRUCLSPの7prefixとuser parametersを通常program codecへ渡す。Native戻り型はVoid/IntegerWithErrno、wire0/3、領域4/8。error領域は8、alignment=trueかつuser引数非空の場合だけprefix総量を16の倍数にするpaddingをerror領域へ足す。必要領域/配列/255総引数制約を先に検査する。procedure名CCSIDとlibrary/nameは別に検査。IASPやSETASPGRPを暗黙実行しない。error code構造のbytesAvailable!=0はAPI拒否としてreplyと一緒に保持し、program RC0だけでprocedure成功としない。errno!=0もその値を保持し、procedure固有の成功判定をライブラリが推測しない。

### command definition / 構築 / 再利用

QCDRCMDDのDEST0100/CMDD0100だけをnative構築対象にする。~~共有IFS出力や追加CHOICE実行を伴うCMDD0200を黙って使わない~~（CMDD0100ならCHOICE呼出しを避けられるという含意は子03 D8の観測/公式記述で撤回）。DEST0200/CMDD0200や追加のCHOICE要求をnativeから暗黙送信しない。ただしCMDD0100でもserver APIが定義先のCHOICEPGMを呼び得るため、定義取得自体は無副作用を保証しない明示操作とし、取消後のremote完了不明を保つ。最初receiver8、availableをchecked加算+8したサイズで2回目、returned bytesをoffset8からUTF8として取り出す（L7）。各サイズ/返却region/UTF8/終端を検査し、定義の変化で再度足りなければChangedDefinitionを返す。自動の3回目を行わない。

`CommandDefinition`はraw XMLとCmd/Parm/Qual/Elemのtree、Min/Max/Len/Type/Rstd/SpcVal/Value/CASE/小数指定等の既知metadata、未知metadataを保持する。未知の型/構造/validation条件があるnodeは`build`の明示Unsupported対象で、受理したように補完しない。構築に関係しないPrompt等はraw保存できる。DTDは使わず、単一root/Cmd/必須attributeと名前/数値/重複を検査する。

`ClValue`はText/Name/Special/Integer/Decimal/Qualified/List/Elementsで構文を分離する。Textは常にapostrophe引用し内部apostropheを二重化、Name/Specialは許可文字集合と定義の制約を検査、Qualifiedは型で受けた要素を/で結合し、list/elementは構文位置にだけ括弧を生成する。raw構文のescape hatch/allowUnknown無し。未知keyword/重複/必須欠落/繰返し超過/制限値違反/値長超過は送信前拒否。commandはlibrary/nameで完全修飾し定義順にkeywordを出す。省略した既定はhostに任せ、勝手に挿入しない。構築は全host validationを実装したという保証ではなく、既知制約の事前検査である。

pure definitionはparse済みsnapshotとして何度もbuildできる。clientの再利用は接続内のbounded cache（最大16件/合計XML1MiB）だけに閉じ、別接続/CCSID/VRM/DS/対象を共有しない。`DefinitionPolicy::Refresh/ReuseSnapshot`をcallerが明示し、既定APIはRefresh。ReuseSnapshotは現在のhost定義の一致を保証しない明示opt-inであり、resultにcached snapshot使用を示す。raw command/program/service/PCML/queue処置を送信した時点でcacheを無効にし、job条件の変化を未検出のまま「新鮮」と扱わない。純粋なparse/build間は再利用可。再接続でcacheを復元しない。

### 非program message queue consumer

`ReceiveMessage`はQualifiedQueue、Selector(Any/First/Last/Next/Previous)、Key(Absent/Bytes4/Beginning)、Wait(NoWait/Seconds1..86400/Forever)、Action(Same/Old/Remove)、receiver176..8MiB、変換CCSIDを明示する。Absentは空白4、Next/Previousはkeyまたは明示Beginning、First/LastはAbsentのみ。zero keyをAbsentへ変換しない。明示Foreverもlocal deadlineを解除しない。

QMHRCVMの9必須引数+明示CCSIDのoptional第10を通常program ownerへ渡す。RCVM0200だけを提供し、error code8byteを検査する。emptyはreturned8/available0だけ。通常は固定176とdata/text/helpのreturned/available、CCSID/conversion status、全rawを保持する。truncatedは成功した部分受信として明示するが、足りない部分を空文字で補完しない。再取得/REMOVE/OLDの再送無し。Remove結果のkeyは無効と型で示し、生の返却4byteは明示borrowだけに残す（L5）。Same/Oldでもkeyの勝手な補完無し。エラー/取消は完了不明を維持する。

### PCML consumer

入力は明示したUTF8 bytesだけ。初期対応はPCML1.0/2.0/3.0/4.0、pcml/program/struct/data、char/int/packed/zoned/float/byte/struct、usage/inherit、count/length/CCSID/outputsize/offset/offsetfrom、struct参照、minvrm/maxvrm、parseorder、passby、entrypoint/returnvalue/epccsid/threadsafe=false。native値は上のValueTypeへ落とす。date/time/timestamp/varchar、XPCML/RFML、bidi変換、OS timezone、threadsafe=true/on-thread、未知version/attribute/namespaceは明示Unsupportedで通信無し。trimはnone/right/left/bothを明示指定の場合だけ適用し、char paddingは別に保持する。chartypeはonebyteのみ、twobyteは未対応。対応外を黙って無視しない。

compileで全ID/重複/構造/参照先型/struct循環/依存辺/parseorder直接子/VRM書式と包含関係/配列次元を検査する。数値属性の相対参照はF19の外側scope探索、struct参照は文書全体の完全名exact検索である。struct定義の子だけをinstance化し、定義のheader属性をaliasへ継承しない。usage継承が全省略で未指定に達した場合は保持し、実行prepareでは明示Unsupportedとする（子04 D8の原典訂正）。VRM区間は各祖先条件との積集合で評価し、空区間は対象外とする。version能力はF14、PCML decimalは31桁、service子はVRM除外前の宣言直接子7まで。入力に必要なcount/length/CCSID/outputsize参照が出力のみで解けなければpreflight error。literal count0はscalar、参照count0は空配列としてN7を守る。入力の空配列はInput(empty)として表せるが、出力/入出力の総容量0になるplanはnative Parameterの非zero容量契約により明示Unsupportedで通信前拒否する。length0はSourceの32byte補完を暗黙導入せず、明示Unsupportedで通信前拒否する。

`prepare(program, InputValues, HostCapabilities)`は全入力を新規native typed値で受け、欠落/余分/型/overflow/文字/配列shapeを検査し、同じprogram/service planを生成する。host VRM外のnodeは送信/結果layoutから除外する。返却容量の既定計算は原典getOutputsizeどおりVRM外の子の寸法も含めるため、除外後の入力/返却layout長と一致するとは限らない（子04 D23・source-layout-t4 case15）。正のoutputsizeは配列を含む当該node全体を上書きする。入力は逐次layoutで、offset/offsetfromは原典どおり返却解釈用。outputsizeは返却受信容量であり入力paddingを勝手に増やさない。参照値/総sizeを予算内で計算する。返却parseorderと出力intに依存するlayoutは、依存が解けた後にrange検査し、cycle/未解決/領域外を値解釈失敗としてraw replyと共に返す。offsetはscalarとcontainerの原典差を保持し、負の参照offsetはscalarでは失敗、containerではskip無しとする。offsetfrom literalは-1以上、無名parentのoriginを捏造しない（子04 D31）。compile/prepare/execute/resultが同じ所有型を使い、別socket serviceを作らない。

## ドメイン固有の考慮

ACS事実はresearch索引へ参照し、コード/コメントは独自に書く。原典ソース/DTDを同梱しない。実機識別子/secret/raw/digestはRAM内のみ。一般のprogram/command APIは副作用を持つ低位能力であり、上位HTTP/MCP/ユーザー所有・信頼設定・UIの認可を代替しない。実機は標準の現在job read、getter、標準command定義、作成成功を確認したown QTEMP queueだけを使用し、finallyで削除/不在確認、取消時はremote完了不明を残す。

## エラー処理 / 異常系

入力/Unsupported/予算/参照/値精度/StrictText、host拒否/API error/部分受信、malformed wire、deadline/取消/IO/完了不明を分ける。errorの数値RCは保持可、外部本文のformatは不可。未知tailを読めた事実と、未知機能を実行できるという主張を分ける。想定外の返信は同じstreamで次要求へ進ませない。

## 検証方針

Source数値表を独立oracleとして要求/返信/RLE/ABI/decimal/PCMLの境界を通常試験で検証する。TCP loopback peerで属性→複数操作の相関、host拒否後再利用、壊れたframe/不足output/余分reply、期限/取消/部分送受信/secret非露出/limit先行検査を反証する。Windows write stallの過去の保証限界を変えず、実際のOS stallとcfg(test)注入を区別する。

各taskは適切なLinux/Windows検証・意味ある変異・独立点検・strict・local commit後に次へ進む。最後にworkspace default/client全体、必要example事前build、compiled Node無し、Linux private Xvfb/Windows launcher回帰、安全実機のSource/Linux native/Windows nativeの2反復を行う。Node/Java/ACS/liveを通常Cargo試験へ依存させない。PCML parser回帰にXXE/entity/depth/count/cycle/重複/長さ不一致/未対応属性を含める。

## 受け入れ基準との対応

- AC1: 各consumerをprogram ownerへ割当て、research索引と明示Unsupported、新規native型/公開面で覆う
- AC2: CommandClientの通常counter属性交換と各program consumer、定義build/run/queue/PCMLを通常peerと安全実機で検証する
- AC3: raw/typed所有を分離しRLE長/usage/63桁/戻り/error/診断を数値表と境界回帰で保持する
- AC4: bounded XML/参照compile/値prepare/共通execute/一括decodeと未対応拒否を確認する
- AC5: 期限の共有、single stream lease、取消close、PossiblySent/CompletedHost、host拒否後再利用と再送無しを反証する
- AC6: allocation前予算、消去owner/固定error、pureとclientの依存境界、意味ある変異と非露出検査を行う
- AC7: Linux/Windows/default/client/compiled Node無し/起動/安全liveの結果と未確認を記録し、公開referenceと親T4/後続入口を同期する

## 複雑度の自己評価

pure値/記述とI/O所有、複数consumer、参照graph、期限/取消/秘密を跨ぐためarchitectureを実施する。製品コードへ進む前に依存方向と所有/例外/検証分担を確定する。
