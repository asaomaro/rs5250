# Native programの値と事前検査

`ts5250_hostserver::program` はpureな名前・能力・引数・値・要求/返信planの契約です。送受信は任意の`client` featureの`CommandClient`が所有し、pure層はsocketを持ちません。値変換だけのためにruntimeを起動しません。定義XML/CDML・typed CL・RCVM0200 message queueもpure planとして使えます。[PCMLのcompile・native値・同接続実行](native-pcml.md)も利用でき、UIへの結線は後続です。

`names` は大文字ASCIIの厳密なobject名とlibrary選択、program/service/command/queue別の用途型を持ちます。暗黙のuppercase、trim、切詰めはありません。procedureは明示CCSIDでstrict変換し、本文のNULとencoded内部NULを拒否して、1..255byteの後ろに終端を1byte追加します。内容は明示borrowでのみ取り出し、Debug/Displayは伏せます。

`HostCapabilities` は認証version・属性replyのdata stream levelとjob CCSIDを受けます。programの255引数条件はsigned VRMの`>=0x70100`、serviceの248引数条件は`>0x70200`です。それ以前はそれぞれ35/7です。未知値を将来版へ補完しません。8引数以上のserviceは全reference、Value32は4byteのinputだけです。NullはDS6以上で受理します。

`Parameter` はInput/Output/InputOutput/Nullを区別し、input空は許可します。output容量0は拒否します。引数の全寸法・mode・能力・合計予算を要求作成より前に検査します。

`ValueType` と `Value` はraw bytes、固定byte幅Text、符号付き/符号無し16/32/64bit、float32/64 raw bits、Packed/Zonedを表します。整数とfloatのwireはbig endianです。floatはNaN payloadも保持し、ACSのNaN正規化を模倣しません。

Decimalは最大63桁の十進digit列とscaleを消去所有し、f64やi128への変換を挟みません。出力scaleへの正確な拡張は可能ですが、余分なscaleやprecision超過を丸めません。wireの正符号はF、負符号はDです。decodeは正A/C/E/F、負B/Dを受け、Zonedの末尾以外のhigh nibbleをFへ限定しません。Packedの偶数precisionの余分な先頭桁が非zeroなら、宣言precision超過として拒否します。ACSはこの余分な桁を数値へ含めるため、typed値の契約に差があります。`CallReply`はrawを別に保持し、typed精度の拒否でも元のbyte列を参照できます。

固定TextはExact/Zero/Spaceのpaddingを明示し、完全な文字単位だけを出します。BOM/NELを本文として保持し、置換・best-fit・不正列を拒否します。decodeはpaddingを暗黙にtrimしません。count/検査後にcaller sliceへemitし、失敗時に部分出力を残しません。消去保証は所有した可変長bufferに限られ、callerのコピーやOS/registerのコピーを含みません。

`ProgramLimits` はnative上限から下げられる予算です。hostの規格上限とは別です。予約前のchecked計算と累積Budgetを使い、限界を超える量を先に拒否します。errorは固定分類で、入力値や外部error本文を保持しません。

既定capは次のとおりです。`with_limit`で下げられますが、host能力の上限や各最大値の同時受理を保証するものではありません。

| 資源 | 既定上限 |
|---|---:|
| FrameBytes / ArgumentBytes / TotalBytes | 16MiB / 8MiB / 16MiB |
| Arguments / Messages | 255 / 256 |
| MessageFields | 1 messageにつき64 |
| XmlBytes / XmlNodes / XmlDepth | 1MiB / 8192 / 32 |
| XmlAttributes / ExpandedValueBytes | 1 elementにつき64 / 1文書の展開値4MiB |
| ArrayElements / ReferenceEdges | 65536 / 32768 |
| CommandUnits | 32702 UTF16 units |
| PcmlInitBytes | 反復変換を含むPCML init字句の累積16MiB（child04 D28） |

TotalBytesは同Budget内のnative所有領域とmetadataの累積です。解放時に返金して残量を隠したり、受信ごとに新Budgetへ替えたりしません。標準allocatorのOOM abort、依存内部buffer、caller/OS/registerの全copyは回復可能・消去可能とは保証しません。snapshot共有のArc control allocationも先課金しますが、標準ArcのOOM abortを固定エラーへ変換する保証はありません。

原典と根拠はwork `20261116-native-hostserver-program` のresearch F8/F20/N6、子 `01-pure-program` のD7と数値観測を参照してください。合成値の試験は実ホスト業務・接続・GUIの合格を示しません。

## RLEのcountとemit

`program::rle` は借用inputとplain総長から仮想zero suffixを参照して圧縮します。escapeは27、同じ2byte patternが5回以上続く場合に反復recordを使い、最大65535回で区切ります。短くならなければ圧縮候補を返しません。途中の非反復部分もpair単位で進み、escapeの後に位相が変わることがあります。1024byteの採用閾値やwire usageは要求作成側の責務です。

展開は構造を全検査して実長を数えてからemitします。空compressedや不完全recordは拒否し、zero-count repeatは長さ0として受理します。宣言長は実長と異なり得るため、このpure codecは宣言長を受け取りません。caller sliceへの失敗時部分書込みを防ぎ、owned版はBudgetで累積容量を検査して消去所有bufferを返します。

## 送信前に完成させる要求

`program::wire` は属性交換、command、programの要求を事前に検査・確保します。属性はclient CCSID13488、既定NLV2924です。commandはDS10以上でUTF16BE1200、それ以前はjob CCSIDを使います。programは用途付き名前とLibrary選択、全引数の寸法/能力を先に検査し、最大長1024byte超で短縮可能なときだけRLEを採用します。未採用時は元inputの末尾zeroを省略します。

`PreparedRequest::into_parts` は返信解釈用の非本文metadataと`BindableRequest`を所有移動で分けます。`bind`は既に完成したframeの相関4byteを書き換え、SecretBytesへ移すだけです。接続の取得、相関番号の採番、送受信はこのpure層で行いません。通常counterの正当性はclient側が担います。

FrameBytesはframe単体の上限です。logicalな全入力/出力容量の上限と、同Budget内の実owned frame/metadata確保の累積TotalBytesは分けて検査します。既にそのBudgetで確保した値の課金は残るため、各capの最大値を組み合わせて常に受理できる保証ではありません。borrowed入力を新たな確保として二重課金しません。nativeが確保するframeとmetadataは送信前に予算へ課金します。

要求構築の成功は、接続・認証・ホストの業務成功を意味しません。送受信は[CommandClient](native-hostserver-client.md)を使用し、通常counterのbindと消去所有frameの送信を既存の認証済みsocketで行います。

## 返信と診断の所有

`decode_attributes` はraw属性返信を保持し、RC0の成功、256/260..264の警告、257..259の既知fatal、未知RCを分けます。実ACS/実機ではRC260/262でも同じ接続の処理が続き、RC259は切断されました。非zeroを一律拒否へ丸めません。短い拒否形は未確認で、既知の36byte/template16 prefixを検査します。

`decode_call` は1要求1terminal frameを扱い、requestのReplyPlanと相関/種別/件数/範囲を検査します。raw、要求出力容量、宣言長、実展開長は別に保持します。非圧縮の末尾zeroは論理suffixで保持し、RLEだけは実長で消去所有します。型の幅不一致や変換失敗でも元のCallReplyを参照でき、業務callをやり直す必要はありません。

診断は実機で確認したCP1102の旧固定形式とCP1106/1107を扱います。宣言長付きstringを観測例の7/10byte等へ一律制限せず、数値prefixと範囲を検査します。未知CP/usage/余分tailはrawとUnsupportedを保持します。messageのCCSID65535もopaqueなmetadataとして保持し、text/job/date/userを自動で文字化・公開しません。

`decode_call`は渡されたBudgetへrawの所有移譲を1回計上し、descriptorとRLE展開を追加します。`CommandClient`は要求準備からraw decode・typed解釈まで同じmutable Budgetを使い、複合操作の二往復やCL/queue解釈でリセットしません。pure APIのcallerも所有scopeに合わせて同じBudgetを渡します。H1の累積通信量は別の予算です。message field capは1message内、message count capはterminal全体です。

`Output::expose_body()`はwire body、`expose_stored_prefix()`は既存の非圧縮prefix又はRLE展開済みownerを借用します。logical zero suffixは後者に追加しません。`copy_range_into`/`copy_into`は検査後に必要なzeroを補い、容量不足・不正rangeではout全体を変更しません。明示materializeやtyped decodeの追加確保はBudgetへ課金します。

構造が正しい属性でもjob CCSIDが未対応ならraw/metadataを保持し、`conversion_supported`はfalse、`capabilities`はNoneになります。`Interpretation::Supported`はwire envelopeの解釈可否で、接続の再利用可否を保証しません。`CommandClient`はfatal/未知RCを別に判断してraw付きClosed結果にし、構造不正/限度超過はclosed conversation errorへ分けます。

## Serviceの7prefixと結果

`program::service::prepare_service`は、service用の引数能力/PassModeと通常programの総引数上限を検査し、QSYS/QZRUCLSPの要求へ7個のprefixを付けます。service名と固定target名の両方をjob CCSIDで事前検査します。procedureはcallerが明示したCCSIDの検証済みbyte列をそのまま移譲し、暗黙に変換し直しません。

| prefix | 形式 |
|---|---|
| qualified service | name10byte＋library10byte |
| procedure | 検証済み本文＋終端NUL |
| return format | big endian u32、Void0 / IntegerWithErrno3 |
| pass formats | 1引数につきu32、Value32は1、Referenceは2 |
| count | user引数数のu32 |
| error | Output専用8byte＋必要なalignment padding |
| return | Output専用、Void4byte / IntegerWithErrno8byte |

alignを指定し、user引数が空でない場合だけ、7prefixのlogical最大長合計が16の倍数になるようerror領域を拡張します。最大error領域は23byteです。errorのbytesProvidedをinputとして創作しません。8引数以上のserviceは全Reference、最大248user引数＋7prefixです。古いDSのNull→通常input fallbackは採用せず、DS6未満はUnsupportedです。

prefixの論理容量、new parameter vector、固定control buffer、最終frame、返信mappingのmetadataを確保前にchecked計算し、予算に入れます。caller所有のprocedure/入力はcloneせずmoveします。`PreparedService::into_parts`は`ServiceReplyPlan`と`BindableRequest`をnoallocで分離し、既存の`ReplyPlan`は`ServiceReplyPlan`が一つだけ所有します。`program_reply_plan()`を通常`decode_call`へ借用してから、planを型解釈へ消費します。

型解釈はprefix output ordinal0/1が元引数5/6に対応すること、要求/実長と幅を検査します。API bytesAvailable非zeroならbytesProvided/bytesAvailableを保持し、未使用の短いreturn領域を業務値として解釈しません。host RC非zeroも業務値を解釈しません。API拒否がなければVoidまたはbig endian int32/errno32を別々に保持します。整数0やerrnoの値からprocedure固有の成功を推定しません。

`ServiceReply`はtyped失敗でも`CallReply`を保持し、追加user出力は`user_output()`から参照できます。output ordinalと元引数indexは別で、user出力の元indexは7以上です。型解釈に使うprefix bufferはzeroizing stack23＋8byteで、元frame全体の複写や追加heap確保をしません。明示`expose_raw`/出力borrow/値getter以外で本文をformatしません。

通常試験は合成値とloopback peerです。SourceのABI geometryはactual ACS bundled `RemoteCommandImplRemote.runServiceProgram`の独立数値観測に紐づけ、未知/旧DSの境界を分けて記録しています。これだけで全service/procedure・全host版の成功を主張せず、標準の安全実機consumerは親統合検証で確認します。


## Bounded XMLとCDMLの保持

`program::xml::Document::parse(SecretBytes, &mut Budget)`はrawを消費し、index/range arenaと展開値の消去ownerを持ちます。UTF8だけ、単一root、正しい終端、XML1.0文字、属性重複と必須separatorを検査します。DTD・外部entity・未知entity・PI・CDATA・非UTF8宣言は拒否し、外部fileやnetworkを探索しません。

原文は変更しません。semantic属性値はliteral TAB/LF/CRをspace、CRLFを1spaceへ正規化し、本文はliteral CRLF/CRをLFへ揃えます。numeric reference由来のTAB/LF/CRはその文字を保持します。trimや空白collapse、NEL変換は加えません。既知/numeric entityも展開長と全metadataを先に数えてから領域を確保します。XmlNodesは保持するelement/textを数え、entity分割イベントも含みます。quick-xml内部のtag copyやallocator全体の消去までは保証しません。

`CommandDefinition::parse(Document, &mut Budget)`はこの同じraw/semantic ownerを消費し、typed metadataだけを追加します。QcdCLCmd→単一Cmd、Parm/Qual/Elem、SpcVal/SngVal/Values→Value等を保持します。CmdName/CmdLib、ParmのKwd/Type、Qual/ElemのType、ValueのValを検査し、名前・数値syntax/overflow・MinMax矛盾・同一commandのkeyword重複を拒否します。CCSID/Min/Max/Lenの省略を既定値へ補完しません。Lenは整数又はdigits.scaleの構文を保持し、型固有の許容範囲は構築時に検査します。

未知型・未知attribute・namespace・未知subtree・validationもrawへ辿れます。parse成功はbuild対応の約束ではありません。`Prompt`等の純情報と、未対応の検証条件を区別します。CASEとexact `Case`も別で、既知CaseはMONO/MIXEDだけ、欠落をMONOへ変えません。Currentの返却形`*CURLIB`はparse/取得できますが、CL構築は現行Unsupportedです。

## Typed CLの構築

`program::cl`のopaque `ClValue`はText/Name/Special/Integer/Decimal/Qualified/List/Elementsをconstructorで分けます。Stringは受取直後から消去owner、group所有/dropの深さは最大32です。任意のraw CLや公開の無制限recursive enumは受け付けません。`ClArgument`はexact keywordと値を所有し、`cl::build`は定義順でkeywordを出します。

| 値・条件 | 現行の構築境界 |
|---|---|
| Text / CHAR | 常に単一引用符で囲み、内部apostropheを二重化。raw値のcaller明示CCSID byte長をLenで検査し、引用で増えるCL長とは分離。CHAR Lenは1..5000 |
| Name / NAME | uppercase ASCII subset、先頭letter/$/#/@、後続alnum/`.`/`_`/$/#/@、最大256。command/library/keyword用object grammarの最大10とは別。定義Lenもbyteで検査 |
| Special | 構文区切り/quote/slash/ampersand等を含まない安全なASCII token。direct Values/SpcVal/SngValのdecoded Valと照合。長いspecialへ通常CHAR Lenを誤適用せず、MapToはhostへ任せる |
| Integer / DEC | INT2/INT4はsigned16/32bit。CLのDECはdigits1..24、scale0..9かつdigits以下。整数Len表記はscale0。programの63桁Decimalと範囲を混同しない |
| Qualified / Elements / List | callerのqualified componentsはCL左→右、Qual metadataとは逆順で検査。必要な括弧だけを生成し、keyword括弧を含む出力深さは最大3 |
| 必須・反復・制限値 | Min/Max、Rstd、既知値集合、型/幅/精度を検査。未知keyword・重複・必要情報不足・未知global条件を拒否し、hostの既定値を挿入しない |

Textのquoted caseは変えず、Name/Specialはnative uppercase subsetだけを受けます。NULは拒否します。AlwUnprt YESはstrict変換が成功する値を保持し、NOの00..3F/FF byte禁止は確定SBCSだけで検査します。UTF/DBCSでのNOはUnsupported、属性欠落時のcontrol値もUnsupportedです。printable UnicodeをUTF8/UTF16のbyte値だけでunprintable判定しません。

`ChoicePgmText`/`ChoicePgmValues`はprompt情報として保持し、後者をRstdの許可値へ加えません。未知型/validation、必要なMin/Max/Rstdや文字Lenの欠落、Full YES、未対応parameter CCSID、DATE/PNAME等はUnsupportedです。DTDVersion2.0へ構築対応を黙って拡大しません。省略したhost既定はhostへ任せます。全host制約を実装したという保証ではありません。

次は取得済み定義に対するpure構築だけです。`TEXT`はこの例のcallerが使うkeywordであり、実際には定義に存在するkeywordを指定します。

```rust
use ts5250_hostserver::program::{
    cl::{self, BuiltCommand, ClArgument, ClValue},
    definition::CommandDefinition,
    error::ProgramError,
    limits::{Budget, ProgramLimits},
};

pub fn build_text_example(
    definition: &CommandDefinition,
    text: String,
    ccsid: u32,
) -> Result<BuiltCommand, ProgramError> {
    let mut budget = Budget::new(ProgramLimits::default());
    let value = ClValue::text(text, &mut budget)?;
    let argument = ClArgument::new("TEXT".to_owned(), value, &mut budget)?;
    cl::build(definition, &[argument], ccsid, &mut budget)
}
```

countで全制約/文字変換/UTF16 unit数/出力長を検査してからexact領域へemitします。`BuiltCommand`は単一のUTF8消去ownerを持ち、`expose_text()`は明示borrow、`into_text()`はcloneなしの所有移動です。実CCSID encodeは後続wire producerの責務です。定義取得とsnapshotのclient policyは[CommandClient](native-hostserver-client.md#定義取得型付きcl接続内snapshot)を参照してください。

## QCDRCMDDとRCVM0200のpure plan

`definition_retrieval::prepare_size`はCommandName/job CCSIDと固定37のDEST0100/CMDD0100から最初の6引数要求を作ります。sizeのreplyを消費して二回目を準備し、full結果は両rawとreturned範囲のUTF8 borrowを保持します。通常のavailableはXML本体＋8、二回目receiverはさらに＋8です。XmlBytes capはheaderを除く本体へ適用します。fitする縮小/増加だけではChangedにせず、full availableがreceiverを超える不足時にChangedDefinitionです。XML closing tag/syntaxは後段Document、ここではchecked範囲とUTF8終端までを扱い、trimやNUL除去をしません。typed失敗から第三要求は生成しません。

`message_queue::prepare_receive`はQSYS/QMHRCVMの9引数（明示変換CCSID時10）を通常program ownerへ渡します。receiverはOutput、errorはInput4zero/Output8です。error bytesProvidedを8として初期化しません。format RCVM0200、selector/actionは固定37、qualified queue20byteはjob CCSIDです。`PreparedReceive`はtyped `QueueReplyPlan`とBindableRequestに分かれ、output ordinal0/1は元引数0/8へ対応します。

`QueueReplyPlan::decode`は全rawを保持してhost RC非zero・API error・empty・messageを分けます。API available非zeroなら未使用receiverをmessageとして読まず、provided/availableを別々に保持します。emptyはreturned8/available0の形だけです。それ以外は固定176byte、returned/available、非整列conversion status127/131、opaque CCSID144/148、data/text/helpの各returned/availableとchecked範囲を検査します。未知tail、識別子、type、日付はrawの明示borrowだけで残します。

returnedの全域が既存prefix又はRLE展開領域にあればborrowだけです。末尾の合法NULがlogical zero suffixへ入る場合は、全寸法を検査してreturned byte数だけを先課金し、消去imageへcopy/zero補完します。receiver全capacityを複写しません。image予算のtyped拒否でもrawを失いません。partialを空文字へ変えず、Text欠落をDataで補いません。Removeの返却keyはInvalidated、Same/Oldはhost keyのままです。

clientによるlocal期限、1回だけの送信、cache無効化と結果の接続dispositionは[queue受信の手順](native-hostserver-client.md#message-queue受信)を参照してください。これらpure/loopback契約の実行口として[閉じたprogram probeとharness](native-hostserver-program.md)を用意しています。合成結果をnative実機やUIの成功へ広げません。PCMLのpure/client契約と検証範囲は[専用reference](native-pcml.md)で区別します。

PCML の `prepare` は、入力を作ったときの `Budget` と独立に、保持中の入力 arena と Text／Raw／Decimal の capacity、node 数と depth を呼出し側の予算へ再検査します。同じ予算を渡した場合も容量を保守的に再課金します。共有 schema の所有量や、既に解放した構築途中の配列はこの再検査に含めません（`20261116-native-hostserver-program/04-pcml` D29）。
