# Native programの値と事前検査

`ts5250_hostserver::program` はpureな名前・能力・引数・値・要求/返信planの契約です。送受信は任意の`client` featureの`CommandClient`が所有し、pure層はsocketを持ちません。値変換だけのためにruntimeを起動しません。定義XML/CL・message queue・PCMLのconsumerは後続です。

`names` は大文字ASCIIの厳密なobject名とlibrary選択、program/service/command別の用途型を持ちます。暗黙のuppercase、trim、切詰めはありません。procedureは明示CCSIDでstrict変換し、本文のNULとencoded内部NULを拒否して、1..255byteの後ろに終端を1byte追加します。内容は明示borrowでのみ取り出し、Debug/Displayは伏せます。

`HostCapabilities` は認証version・属性replyのdata stream levelとjob CCSIDを受けます。programの255引数条件はsigned VRMの`>=0x70100`、serviceの248引数条件は`>0x70200`です。それ以前はそれぞれ35/7です。未知値を将来版へ補完しません。8引数以上のserviceは全reference、Value32は4byteのinputだけです。NullはDS6以上で受理します。

`Parameter` はInput/Output/InputOutput/Nullを区別し、input空は許可します。output容量0は拒否します。引数の全寸法・mode・能力・合計予算を要求作成より前に検査します。

`ValueType` と `Value` はraw bytes、固定byte幅Text、符号付き/符号無し16/32/64bit、float32/64 raw bits、Packed/Zonedを表します。整数とfloatのwireはbig endianです。floatはNaN payloadも保持し、ACSのNaN正規化を模倣しません。

Decimalは最大63桁の十進digit列とscaleを消去所有し、f64やi128への変換を挟みません。出力scaleへの正確な拡張は可能ですが、余分なscaleやprecision超過を丸めません。wireの正符号はF、負符号はDです。decodeは正A/C/E/F、負B/Dを受け、Zonedの末尾以外のhigh nibbleをFへ限定しません。Packedの偶数precisionの余分な先頭桁が非zeroなら、宣言precision超過として拒否します。ACSはこの余分な桁を数値へ含めるため、typed値の契約に差があります。`CallReply`はrawを別に保持し、typed精度の拒否でも元のbyte列を参照できます。

固定TextはExact/Zero/Spaceのpaddingを明示し、完全な文字単位だけを出します。BOM/NELを本文として保持し、置換・best-fit・不正列を拒否します。decodeはpaddingを暗黙にtrimしません。count/検査後にcaller sliceへemitし、失敗時に部分出力を残しません。消去保証は所有した可変長bufferに限られ、callerのコピーやOS/registerのコピーを含みません。

`ProgramLimits` はnative上限から下げられる予算です。hostの規格上限とは別です。予約前のchecked計算と累積Budgetを使い、限界を超える量を先に拒否します。errorは固定分類で、入力値や外部error本文を保持しません。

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

返信は新しいreply用Budgetへrawの所有移譲を1回計上し、descriptorとRLE展開を追加します。H1の通信量予算や送信済み要求のBudgetとは別です。message field capは1message内、message count capはterminal全体です。`copy_into`や明示materialize/typed decodeも部分公開と追加確保を区別して検査します。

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
