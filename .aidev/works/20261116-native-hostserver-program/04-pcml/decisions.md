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

## D8: T2の実原典と52純粋観測でscope・usage・VRM・pathを確定する
- 背景: rootが実ACS PcmlSAXParser.augmentTree、PcmlDocNode.getQualifiedName/getUsage/resolveRelativeNode、PcmlProgramのpath/属性/実行前条件/parseorder、PcmlDataの型幅/参照/VRM、QSYSObjectPathName.parseを直読した。独自helperでstrict constructorと純粋metadata/path getterだけを2fresh JVMへ与え、52結果が一致した。null AS400でsocket/callProgramは使用していない
- 破棄: 親research F19の「最上位既定はinputoutput」は、getUsageの途中の分岐だけを見た誤った結論だった。実際のrootはnoarg構築でusage0となり、全省略aliasの子も0であることを実測した。元主張は取り消し線で残し、compileでは未指定を保持し、prepareではUnsupportedとする。勝手なinputoutputを生成しない。別の定義header usage/countもaliasへコピーしない
- 事実: structは文書全体の完全名exact検索で、数値属性参照だけが外側scope探索。S.v/p.a.v/p.b.vはそれぞれS.n/p.a.n/p.b.nへ解決し、再利用instanceを分離する。匿名のqnameは数値identityと別であり、匿名親の子にも架空の文字列名を与えない。scope探索中の空qnameは元tokenのglobal検索を試す
- 事実: parseorderはASCII space/tab/newline/CR/FFで区切る直接子名。subset・重複をSourceは受理し、指定順だけを返却解釈に使う。未列挙の子を自動で追加しない。VRMはuppercase V/R/Mと数値3成分、version1..255/release0..255/modification0..255、plus/leading-zeroも受理。空は未指定、min>maxもconstructorは受理する。nativeは祖先を含む条件の積集合を持ち、空区間を除外する
- 事実: path欠落は/QSYS.LIB/<program名>.PGM、明示空はpath parserが拒否。library成分欠落はQSYS、%LIBL%と%CURLIB%は専用selector、componentはASCII大文字へcanonicalizeして既存の厳密ObjectNameへ接続する。余分なQSYS.LIB library成分は拒否。既存names公開constructorや任意IFS/IASP検索は変えない。service子7はVRM除外前の宣言直接子数で、普通programへのentrypoint/returnvalueを拒否する
- 事実: int precisionはmissing/blankと明示0を区別する。missing/blankはsigned、非空は幅2なら15/16、幅4なら31/32、幅8なら63/64だけ。decimalはdigits1..31/scale0..digits、他型への非空precisionは拒否。length参照はchar/byteのみ、値参照はint、named offsetfromはancestorだけ。これらは原典直読の事実であり、52観測全てがこれらの条件を実行したという意味ではない
- 根拠・範囲: verification/source-compile-t2.jsonに52のclosed観測と条件を保存する。vendor source/DTD/コメント/実payloadを取り込まず、通常CargoにJava/ACSを要求しない。wire・host・native値/layout/実行成功の証拠ではない。T2の追加探索は親F19の実root/clone owner追補1、path ownerのcase/selector追補1、数値Unicode追補1をroot3として計上し、coding累計7。authorの追加内部探索は別に最終確認する
- 同pathアンカーの補足: library selectorもpath内でASCII大文字へcanonicalizeされる。/qsys.lib/%libl%.lib/a.pgmと/qsys.lib/%curlib%.lib/a.srvpgmの2純粋条件を2fresh JVMで確認し、source-selector-t2.jsonへ分離保存した。未知selector/IASPの非対応と既存ObjectNameの厳密性は維持する

## D9: metadataの整数認識をUnicode BMPも含むchecked字句へ統一する
- 背景: SourceのInteger.parseIntはArabic BMPの١/fullwidth１をliteral1、supplementaryの𝟙を参照名として扱った。後者の同名int init3を参照するとsize3、前者はsize1となり、ASCIIだけの分類は意味を変える。既存T1の「全token整数判定」は維持し、使用するdigit集合を補正する
- 決定: signはASCII +/-、digitは実Java21 Character.digit(char,10)を全BMPで調べた37個の連続10文字rangeとする。checked i32認識の共通helperをdimension/precision/epccsid/origin/VRMへ使う。supplementary digit、途中の不正文字、overflowは元の属性種別の参照又は拒否へ送る。raw/semantic文字列は変更せず残す。~~usageの明示空文字もSource setterどおりInheritとして保持する~~（D11で撤回: strict XMLのenum検証が先に拒否する）
- 限界: 既存public値codecやJS coercionを導入せず、PCML metadataのSource字句事実だけを実装する。37rangeはruntime依存を要求しない数値事実であり、通常testへvendorやJVMを入れない。将来JDKのdigit集合変化を無条件追従しない。新oracleを独自作成し、Unicode literalが同名refに化ける反例を通常Rustで検査する

## D10: array次元と参照先の位置prefixを別々に保持する
- 背景: authorからの具体例に対しrootが実PcmlData/Struct.isArray、getDimensions、resolveIntegerValue、getPcmlDataValuesを直読した。literal count0はscalar、ref countは値0でもarrayであり、型にcount属性が存在するだけで次元を増やしてはならない。独自null-AS400 helperへ10caseを2fresh JVMで与え、結果一致した
- 事実: same-arrayの参照値2/5が各要素のsize2/5になり、別sibling-arrayでも位置0/1は2/5、参照先の範囲外位置2は拒否された。scalarからarray値を参照するとindex不足で拒否され、scalarへ明示余剰indexを与えてもscalar内部の値へarray shapeは付かない。内側arrayからscalar7は7、外側array値5は先頭indexの5を使う。literal0のstructはscalarで値6を参照した
- 決定: compileはarrayとなるancestorの列とresolved targetを保持する。実際の値参照はtarget自身の次元数に対応する先頭index列を検査し、異なるarray系列というだけでは拒否せず、足りないindexや範囲外を黙って0/flattenへ変えない。count評価は自身の新次元indexを追加する前、length等は該当値の保持する次元文脈で行う。詳細runtime値の合格はT3以降へ残す
- 根拠・範囲: verification/source-array-t2.json。通常Cargoへvendor/Java/実値を入れない。これはSource純粋size計算でありnative layout/実行の合格ではない。参照index ownerの追補をroot追加探索1としてT2 root4/coding累計8、author内部探索は別に確認する

## D11: setterの空文字既定をstrict XML受理へ読み替えない
- 背景: D9のusage空文字許可はsetterだけを根拠にした誤判断だった。rootがstrict constructorへ空属性10caseを与えると、usage/passby/trim/chartype/returnvalue/threadsafeはDTD enum検証で拒否され、entrypoint/epccsid/parseorderとdata structの空は受理された。setterへ達する前の層を省いてはならない
- 訂正: D9の空usage主張を取り消し線で撤回し、T1のenum空文字拒否を維持する。非enum metadataの空は元のsetter sentinelへ従う。type!=structへのstruct属性検査は非空の場合だけで、空は無指定相当。原典直読に加えstrictの入口で観測し、数値Unicode補正とは別の回帰にする
- 根拠・範囲: verification/source-blank-t2.jsonに2fresh一致の10closed結果だけを保存し、vendor XML診断やDTD文言は保存しない。rootのenum admission追補1をT2 root5/coding累計9として記録する。これはSource constructor admissionでありnative compile/値/実行成功の証拠ではない

## D12: array要素の位置文脈も依存グラフへ入れる
- 背景: T2 R1独立点検は、struct s count='s.n'の子int nを明示辺s→nだけでcompile成功させるmust1を指摘した。nの位置を確定するにはsのcountが先に必要なので、array文脈の暗黙依存を落とすと循環検査と依存順が成立しない。rootも同じ欠落を内部読解で確認した
- 決定: 最寄りのarray ancestorへ向かう文脈辺を明示し、辺数/metadata予算と非再帰の依存順/循環検査へ含める。count評価では自身の新indexを追加する前というD10の契約を維持する。普通の外側scalar→array→array内の値は有効順を持ち、子又は孫の値へ向かうcount循環はcompileで拒否する
- 影響: CLI report T2 findings1を修正前に記録済み。通常重点25、補正前Linux pure215/client311/同compiled Node無し311は成功したが、この欠落を含む原文なので最終成功へ読み替えない。修正後に独立R2と適切な両OS・変異・復元検証を行う

## D13: 展開で登録されたstruct名の可視時点も保持する
- 背景: rootがaugmentTreeのhash登録とcloneの範囲を再読し、original XMLの完全名だけを検索すると有効な展開後struct名を落とすと気付いた。独自S{X{n}}をp.aへ展開した後、p.bからstruct='p.a.X'を指すSource constructorは受理し、p.bをp.aより前へ置くと拒否した。さらにprogramを元struct宣言より前へ置き、cloneされるXとその参照alias Yの宣言順を両方向で測ると両方受理した。全children subtreeの登録は個々のchild訪問より先なので、登録済み未訪問のXも可視である。2fresh JVMで4case一致した
- 決定: struct完全名exactは維持し、元XMLの宣言は最初から存在、cloneで新しくできた完全名はその展開後に可視となる順序を保持する。単なる元source名索引、未来のcloneまで一括解決する固定点探索、実行時文字列探索へ置き換えない。再利用定義のchildrenと展開instanceの親/参照/usageを別々に扱い、全追加arenaと一時索引を予算へ含める
- 構造: 可視性が変わるため旧count/emit二走査を廃し、checkedなcapacity予約前課金のnumeric plan arenaを一度構築し、そのまま最終arenaへ移譲する。元sourceとcloneの登録状態/展開中/完成を区別し、既に展開された子を元sourceへ戻して再解決しない。raw/semanticのコピー、文字列索引の複製、実行時解決を作らない
- 根拠・範囲: verification/source-expanded-struct-t2.json。これはSourceのstrict constructor admissionでありnative値/layout/実行成功ではない。Source側で既に展開された子もcloneされる事実はaugmentTreeとPcmlDocNode.cloneの直読に基づく。vendorコード/コメントをコピーしない
- 探索: 展開後global名の可視性追補1に加え、usageの別経路確認でdescriptor ownerを探してjavapしたが採用事実は増えなかった探索1も数える。T2 root7/author0、coding累計11。後者を成果なしとしてゼロへ隠さない

## D14: T2の最終原文と反証・復元を同じreceiptへ結ぶ
- 決定: 最終Linux/Windowsのpure221/client317、同34 compiled Node無し317、両feature examples/clippy、Linuxfmt/pure/workspace checkが成功した。19種類の変異は全てexact1testの行動失敗で検出し、Source復元後の重点40を両OSの通常/Node無しで再成功、両feature clippyとfmtも再成功した。Unicode変異を同じ条件で1回重複実行したため20実行/19種類と区別し、unique coverageを増やさない
- 根拠: verification/t2-verification.jsonへ最終6原文hash、補正前Linux215/311、R1must1とR2zero、Clippy question_mark1箇所の同値補正、全変異/復元、各Source観測表への対応を保存する。最終hashは変異前後で一致を確認した。R1のarray文脈欠落とrootの展開後名・scope/metadata補正を、補正前の成功で検証済みとはしない
- 影響: T2 root5観点/strict/秘密検査/明示stage/local commit/clean確認後にT3へ進む。追加探索T2はroot7/author0、coding累計11。T2は静的graphまでであり、native入力/値/動的layout/実行の合格やSourceの全書式対応へ読み替えない
