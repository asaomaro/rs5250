# 決定記録

## D1: 親T4のscopeを既存XML/値/program owner上の7taskへ落とす
- 背景: 子03はb9e4971で正式test/review済み、cursorが子04へ進んだ。親design/architecture/researchを継承し、子で要件/scopeを再決定せず再分割もしない。rootが現物XML/Value/名前/guardと実ACS pcml.dtd、PcmlData.checkAttributes、PcmlDocNode.getUsage/resolveRelativeNode、PcmlProgram.checkAttributes/getPath、PcmlDataValues.parseBytes/convertValueを開き直した
- 決定: typed parse→compile graph→bounded native値/codec→入力prepare→返却layout/atomic結果→client→cross/referenceの7taskを直列で実装する。新しいXML parser、decimal/strict text、認証/socket/独自sendを複製しない。raw XML/typed metadataを一つのownerから辿り、公開recursive enum/旧JS値wrapperや自動外部file探索を追加しない
- 理由・代替案: grammarの受理、静的参照の成立、能力/入力値によるlayout、返却intに依存するdecodeは検査時点が異なる。一つの巨大taskにせず各中間契約を通常pure/peerで反証する。入力と出力layoutは共通の型/checked evaluatorを所有元にし、方向依存のoffset/parseorderだけを分ける
- 影響: rootは原典/実機/OS/Cargo/fmt/変異/工程/台帳/commitを担当し、author/点検は内部Rustだけ。各taskを検証/独立点検/strict/local commit/clean確認後に次へ進む。SourceのN4/N7/L1/L6をnative実行の合格へせず、最終probeと安全native実機は子05/親へ残す

## D2: task開始時の原典追補と未確認を分ける
- 事実: 実DTDはdata nameをoptional、struct/program nameをrequiredとする。nativeは全nodeに数値identityを持たせ、名の無いdataを文字列名の捏造でref解決しない。公開値は明示typed schema/nodeの選択を通し、未知の参照や別schemaのIDを黙って解決しない
- 事実: PcmlProgram.getPathはpath欠落時にQSYS namespaceのprogram名.PGMを使い、QSYSObjectPathName.parseはlibrary component欠落時QSYSを選ぶ。path/objectの厳密検査とPCMLの字句解釈は既存names ownerへ接続し、任意IFS/IASPやsearch fallbackを追加しない。文字大小や追加path表現の細部はT2前にrootが必要な事実を確定する
- 事実: PcmlProgramのentrypoint/returnvalueはversion>=2、threadsafe指定>=3、epccsid>=4、data passbyはversion>=2かつprogram直接子、trim/chartype>=4。既知versionを無視して機能を後方適用しない
- 事実: offsetfromの名前参照はint値参照ではなくancestorの起点を指す。count/length/ccsid/offset/outputsizeのint値参照と別のedgeとしてcompileする。返却parseBytesは指定offsetがcursorより前なら巻き戻さず、前進分だけskipする。入力側へ出力offsetを勝手に適用しない。配列/structと合わせた数値oracleはT5前にrootが実ACSで確認する
- 事実: init欠落時にPcmlDataValues.bytesToValueは未設定nullを返し、勝手なzero/default値を生成しない。initのbyte token/数値表現等は既存値codecの契約と原典をT3前にrootが照合し、未確認を推測しない。Javaの値coercionをnativeの公開wrapperへ持ち込まない
- 限界: ここでは原典の事実を確認しただけで、Sourceの新しいlayout/実機/値成功を測定したとは記録しない。vendor DTD/コード/コメントを追跡へ取り込まない

## D3: T1の所有XML入力も保持capacityを予算へ結ぶ
- 背景: rootがT1アンカーのxml::Document::parse/admit/parse_copyを読んだ。owned SecretBytesを消費するparseはraw.lenだけをTotalBytesへ数え、callerが予約した余分なVec capacityを保持する。借用copy側はraw.lenの新しいallocationであり同じ意味ではない。前子T9のcapacity規則は移譲されたXML ownerにも必要である
- 決定: T1のbounded入力検査として、共有admit核へその経路が保持する容量を渡す。owned parseはSecretBytes::capacity、borrowed-copy parseは必要なcopy長を使い、XML論理byte cap/grammar/node/展開の計算は変えない。metadata予約より先にcheckedな全保持量を課金する。元XMLを縮小/複写して見かけを合わせない
- 理由・代替案: PCMLが移譲XMLを保持する新しいconsumerであるため、共有入口を経由した容量境界をT1で反証する。前子の正式R2はClValue容量の解消と差分へ絞る規律に従ったもので、無関係な旧XML処理まで再差し戻ししていない。今回の新T1で対象xml/limitsに沿って処理する
- 影響: T1の既存アンカー内でowned XML capacity直前拒否/exact成功とlogical XmlBytesの区別をrootが旧sourceで行動反証し、authorが共有核を修正する。新parser/外部参照/公開API/新scopeを増やさず、T5の借用copy/累積Budget回帰も維持する。これはallocatorのページ量や内部copyの完全消去を保証するものではない

## D4: T1のSource grammarを独立した31合成条件で確認する
- 背景: rootが実ACS pcml.dtd/PcmlDocNode/PcmlProgramの文法・名前・版条件を開き、actual jarのSystemProperties定数をjavapで確認した。own scratch helperはnull AS400/source-PCML/strict parseで31個の独自XMLを2fresh JVMへ与え、全case一致（受理15/拒否16）した。callProgram/socket/liveなし
- 事実: data nameの欠落/空/ASCII/Unicode/内部slash/内部percentは受理、dot/ASCIIspaceを含むものと先頭percent/slash/colon/角括弧は拒否した。program entrypoint/returnvalueはv1拒否/v2受理、threadsafe=falseはv2拒否/v3受理、epccsidはv3拒否/v4受理。passbyはv1拒否/v2program直接子受理/struct子拒否、trimとchartypeはv3拒否/v4受理。空root/空structは拒否、空programは受理した
- 決定: nativeの名前をhost ObjectNameへ一律変換せず、元symbolを保存して同じ文法上の境界を検査する。Sourceがv4 chartype=twobyteを受理した事実と、designがnative twobyteを明示未対応とした境界を別記する。Source受理をnative対応へ勝手に拡大しない
- 根拠・限界: verification/source-parse-t1.jsonにclosed結果と独自入力の属性manifestだけを保存する。vendor DTD/Java/実XMLは取り込まない。これはconstructorのparse admissionであってlayout/値/実機/nativeの合格ではない。通常CargoはJava/ACS/liveを使わない。owned XML capacityのroot旧source行動反証は別receiptへ分ける

## D5: T1の追加原典/実測に合わせ属性と数値tokenの先行仮定を破棄する
- 背景: 初回authorはprogramへusage/minvrm/maxvrmを許し、requiredなnameは非空と仮定し、数値で始まる寸法tokenを常にliteral扱いした。rootは実DTD/PcmlProgram属性表/PcmlDataとPcmlDocNodeのsetterを開き直し、追加placement5/numeric16を各2fresh JVMのstrict constructorで測り全一致した
- 訂正: programのusage/minvrm/maxvrmはSourceが拒否するためnativeもUnsupportedとする。required nameは属性の存在を要求するが、Sourceが受ける空program/struct名を非空の独自条件で拒まない。数字で始まるsymbolやint32を超えるtokenは、全tokenの整数認識が失敗すれば参照として保持する。leading plus/minus-zeroと空の数値属性、空entrypoint/epccsidもSourceが受ける。raw属性の存在/文字列は残し、Sourceのsentinel以外を創作しない。実際の参照型/解決/値・layoutはT2以降で検査する
- 反証: root独立placement/numericの2testは補正前にexact1testずつ行動失敗した。補正後は両oracleを含む3+通常9+XML9の21が成功。通常test内に残った旧count空文字拒否の期待値1はSource事実で撤回した。初回Linux全体190/286はこの補正前の原文であり、最終sourceの両OS行列を再実行する
- 付記: 初回compileは借用iteratorのtemporary lifetime E0716を1箇所で検出し、schema寿命だけをcaptureするuse句へ修正した。compiler拒否を行動反証に数えない。QName rootのUnsupported分類もrootが先にkindを通す最小補正をauthorへ返して維持した。data type必須は実DTDのREQUIREDで確認した
- 出所/限界: verification/source-{parse,placement,numeric}-t1.jsonとgrammar-counterexamples-t1.md。vendor XML/DTD/Javaは持ち帰らず、独自入力のclosed結果と属性manifestだけを保存。これはparse admissionでありlayout/host/native成功の証拠ではない
- 探索: author追加0。rootはstrict property定数のowner照合1、program属性/空required名の追補1、整数/ref/空属性のsetter追補1、T1合計3/coding累計3と記録する。owned XML容量はplanning D3の既知アンカー内で追加探索に数えない

## D6: EMPTYのlexical内容を共有XML ownerから識別する
- 背景: rootはdata EMPTYをsemantic element child数だけで検査すると、XML readerが保存しないcommentやWhitespace textを許すことに気付いた。実ACS strict constructorへ独自5caseを2fresh JVMで与え、space/newline/reference-space/commentは拒否、空のstart/end pairは受理することを確認した。旧nativeでexact1testの行動失敗を確認した
- 決定: XML scannerの既知start/end位置からelementにlexical内容があるかのbooleanだけを保存し、Node::has_lexical_contentで明示参照する。text nodeはNone。PCMLはdataがSome(true)なら拒否し、他のelementのignorable whitespaceは維持する。別XML parser、raw copy、文字列の手探りによるtag解析は作らない。descriptorのsizeofは共有の先行予算計算へ自動で入る
- 根拠: source-empty-t1.jsonとempty-counterexample-t1.md。独立XML回帰はquoted attribute内の>、self-close/空pair、ignored comment、text/ref、子element、BOMを区別する。根拠はSourceの実観測であり、標準XMLの一般論でSourceの受理を推測しない
- 影響: T1既存xml ownerアンカー内にlexical metadataを補足し、この追加owner契約の探索1を計上する。author0/root合計4、T1/coding累計4。R1taskcheck0の後に同じEMPTY規則を新規としてR2へ再提示する。両OSの192/288行列は補正前なので保存し、最終sourceで全行列を再実行する。23重点は成功、Sourceのlayout/値/host実行や未知comment機能を対応済みへしない

## D7: T1の最終原文へ検証と初回失敗を結ぶ
- 決定: 最終Linux/Windowsはpure194/client290、同32 compiled Node無し290、両feature examples/clippy成功、Linuxfmt/pure/workspace check成功。21変異は全てexact1testの行動失敗で検出し、全原文復元後に重点23＋借用copy1の計24を両OS通常/Node無しで再成功、両feature clippyとfmtも成功した。taskcheck R1/R2は0件
- 根拠・範囲: t1-verification.jsonに最終原文hash、初回compile E0716、補正前Linux190/286、lexical補正前両OS192/288、旧期待値の失敗、rootの4行動反証と各Source constructor表を分けて保存する。各再実行/OS/feature/反証は重なるのでunique coverageへ合算しない
- 影響: root5観点/strict/秘密検査/明示stage/local commit/clean確認後にT2へ進む。T1/codingの追加探索4（author0）を維持。T1は既存XML ownerとtyped grammar/存在metadataだけで、型幅/precision/参照/usage継承/VRM/値/layout/executeの合格ではない
