# Native programの値と事前検査

`ts5250_hostserver::program` はpureな名前・能力・引数・値の契約です。この段階ではprogram/serviceの送受信やPCML実行を提供しません。I/Oは任意の`client` featureに分け、pureな値変換のためにruntimeを起動しません。

`names` は大文字ASCIIの厳密なobject名とlibrary選択、program/service/command別の用途型を持ちます。暗黙のuppercase、trim、切詰めはありません。procedureは明示CCSIDでstrict変換し、本文のNULとencoded内部NULを拒否して、1..255byteの後ろに終端を1byte追加します。内容は明示borrowでのみ取り出し、Debug/Displayは伏せます。

`HostCapabilities` は認証version・属性replyのdata stream levelとjob CCSIDを受けます。programの255引数条件はsigned VRMの`>=0x70100`、serviceの248引数条件は`>0x70200`です。それ以前はそれぞれ35/7です。未知値を将来版へ補完しません。8引数以上のserviceは全reference、Value32は4byteのinputだけです。NullはDS6以上で受理します。

`Parameter` はInput/Output/InputOutput/Nullを区別し、input空は許可します。output容量0は拒否します。引数の全寸法・mode・能力・合計予算を要求作成より前に検査します。

`ValueType` と `Value` はraw bytes、固定byte幅Text、符号付き/符号無し16/32/64bit、float32/64 raw bits、Packed/Zonedを表します。整数とfloatのwireはbig endianです。floatはNaN payloadも保持し、ACSのNaN正規化を模倣しません。

Decimalは最大63桁の十進digit列とscaleを消去所有し、f64やi128への変換を挟みません。出力scaleへの正確な拡張は可能ですが、余分なscaleやprecision超過を丸めません。wireの正符号はF、負符号はDです。decodeは正A/C/E/F、負B/Dを受け、Zonedの末尾以外のhigh nibbleをFへ限定しません。Packedの偶数precisionの余分な先頭桁が非zeroなら、宣言precision超過として拒否します。ACSはこの余分な桁を数値へ含めるため、typed値の契約に差があります。後続のreplyはrawを別に保持する設計です。

固定TextはExact/Zero/Spaceのpaddingを明示し、完全な文字単位だけを出します。BOM/NELを本文として保持し、置換・best-fit・不正列を拒否します。decodeはpaddingを暗黙にtrimしません。count/検査後にcaller sliceへemitし、失敗時に部分出力を残しません。消去保証は所有した可変長bufferに限られ、callerのコピーやOS/registerのコピーを含みません。

`ProgramLimits` はnative上限から下げられる予算です。hostの規格上限とは別です。予約前のchecked計算と累積Budgetを使い、限界を超える量を先に拒否します。errorは固定分類で、入力値や外部error本文を保持しません。

原典と根拠はwork `20261116-native-hostserver-program` のresearch F8/F20/N6、子 `01-pure-program` のD7と数値観測を参照してください。合成値の試験は実ホスト業務・接続・GUIの合格を示しません。

## RLEのcountとemit

`program::rle` は借用inputとplain総長から仮想zero suffixを参照して圧縮します。escapeは27、同じ2byte patternが5回以上続く場合に反復recordを使い、最大65535回で区切ります。短くならなければ圧縮候補を返しません。途中の非反復部分もpair単位で進み、escapeの後に位相が変わることがあります。1024byteの採用閾値やwire usageは要求作成側の責務です。

展開は構造を全検査して実長を数えてからemitします。空compressedや不完全recordは拒否し、zero-count repeatは長さ0として受理します。宣言長は実長と異なり得るため、このpure codecは宣言長を受け取りません。caller sliceへの失敗時部分書込みを防ぎ、owned版はBudgetで累積容量を検査して消去所有bufferを返します。
