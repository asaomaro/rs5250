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

## D15: 入力はschema/programに結ぶflat ownerとし、欠落をprepareまで保持する
- 背景: T2を3dea258へcommit/clean確認してT3へ進んだ。型付きscalar/struct/arrayと借用nodeを組み合わせ、旧Java/JSの再帰object/名前wrapperを再現しない。既存Value/Decimal/StrictCodecとcompiled graphのidentityを使う
- 決定: opaque InputValueはflat arena、InputValuesはCompiledProgramへのaffinityを持つ。提供された値の型/親子/重複/余分/静的配列shapeを検査し、匿名nodeにも文字列名を捏造しない。欠落はAbsentのままで、VRM/直接引数のdirection/init/動的寸法に基づくrequired判定はT4へ置く。scalar/array payloadとfieldのcontainerを区別し、literal0はscalar、ref0の可能性はarrayとして保持する
- 所有: Text/Raw/Decimalと移譲Vecは論理lenでなく保持capacityを先行課金する。新しいscalar/container nodeだけArrayElementsへ数え、移譲済childrenをlogical nodeとして再加算しない。metadataと一時flatten/index arenaは新規確保全量を累積Totalへ入れる。scalarもdepth/node cap0を通らない。既存childrenと値はmoveし、initで新規確保した同じownerをscalarへ移す際に二重課金しない
- 影響: compileに同owner確認/同owner node viewのprivate helperだけを追加する。ScalarCodecへ渡すlengthはresolved PCML lengthで、char/byte/int/floatはwire byte幅、packed/zonedはdigits。寸法評価/VRM除外/layout/返却tree/clientは本taskで作らない。既存Decimal::parseのASCII/無exponent公開契約は変えず、異なるPCML init字句だけを借用核で読み、Decimal::new/decimal_shape/ValueTypeへ結ぶ

## D16: Sourceの初期値字句を測り、情報を捨てる変換をnativeへ持ち込まない
- 背景: rootが実PcmlDataValues.convertValue/bytesToValue/byteLength/trimStringとBinaryConverter.stringToBytesを直読し、null-AS400 strict constructor/value getter/純粋trimへ独自入力を与えた。source-values-t3.jsonの84結果とsource-value-edges-t3.jsonの30結果は各2fresh JVMで一致した。Sourceのconstructor受理をwire幅の合格へしない
- 事実: init欠落はmissing、char空/空白は保持。intはASCII符号/BMP Nd、空白/radix prefixは拒否。unsigned16/64のconstructorは負値や幅超過も受けるが、nativeは既存typed幅の範囲を検査し、整数切捨て/Java Numbercoercionを入れない。decimalはplus/BMP Nd/.5/5./e/EとUnicode exponentを受け、SourceはHALF_EVENでtarget scaleへ丸め、negative-zero signを失う
- 決定: decimal initは借用字句からexact rescale/zero extensionだけを許し、非zero桁を落とす丸めを拒否する。native Decimalの負zeroをinitでも保持する。元の字句はschema ownerに残し、既存caller Decimalのscale契約は変更しない。Sourceが捨てる情報へ合わせないというAGENTSの例外を、丸め1.235/1.245と負zeroの実測で適用する
- byte: Sourceはliteral space/commaでtoken化し、Java signed Byte.decodeのradix規則を試し、その後ASCII hex fallbackを使う。空はzero、以後は最後のbyteをrepeat。BMP NdとByte.decodeのASCII/全角hex字、ASCII prefix判定を区別する。XML literalTABのspace正規化とnumeric-ref TABの保持は共通XML ownerに任せる
- byte例外: Sourceは128/255/12AB/00ff/ABCや複数byteのquoted hexをbyte列へ変換してfirst byteだけ取り、幅を超えるtokenも捨てることを実測した。nativeはexact単一byte fallbackとrepeat-lastを扱い、余分tokenや複数byte fallbackは明示拒否する。prefix0x/0X/x'..'/X'..'、odd nibble、sign/#を除かないfallbackとUnicodeの段階差も検査する。単にu8のdecimal/radix parserへ読み替えない
- 探索: T3はrootがbyte fallback owner1、浮動小数のdelegate owner/字句1、文字converter owner/byte幅1を追補した。ここまでroot3/coding累計14。authorの追加探索は最終freezeで確認する。vendorの表現/コード/コメント/DTD/実payloadを取り込まず、各receiptは独自合成入力のclosed数値だけとする

## D17: charはbyte幅と厳密padding、trimは明示指定のSource順序へ結ぶ
- 事実: PcmlDataValues.getLength/byteLengthとPcmlDocument.getConverter、actual AS400Text bytecodeを直読した。char onebyteのlengthはCCSID1200/1208/930でもbyte幅そのもので、文字数へ乗算しない。source-text-t3.jsonの5純粋constructor/encode結果は2fresh一致。AのCP37/1200、あのUTF8/930でspace patternを確認し、UTF16幅3が半端なspace unitを残す例も分離した
- 決定: nativeは既存ValueType::Text Padding::Spaceとstrict codecを使い、完全なpadding unit、無置換、BOM/NEL/mixed closureの既存契約を維持する。Sourceのbyte幅/space encodingを使いながら、不完全unitや切捨てを黙って許さない。init/input textはtrimせず、明示trimだけをdecode後へ適用する。無指定でSourceが行うright trimは、padding情報を保持する既存designどおり導入しない
- trim: SourceはNUL/ASCIIspaceだけを右から先に取り、left/bothの左loopはstartOffset < remaining UTF16-unit数で各除去ごとstart++/remaining--となる。leftの全space4文字は2文字残り、4space+Aは1space+A、3space+emojiはemojiとなる。tabs/NBSPは保持。この情報を残すquirkを慣用trim_startへ置換しない。除去後の旧tailも消去してから短くする

## D18: float initは借用字句からIEEE bitsへ落とす専用核を共有する
- 背景: actual PcmlDataValues.convertValueはFloat/Double.valueOfへ委ねる。rootはそのdelegateへ独自46literalを2fresh JVMで与え、binary32/64の92bit/拒否結果が一致した。source-float-init-t3.json。実PCML constructor/value getterの別8float結果とも照合し、Java delegateの観測をhost実行へ読み替えない
- 決定: decimalはSource字句を先に検査してRust標準の各precision parserへ、hexは任意長mantissaの先頭precision+guardとstickyから一度だけties-evenでIEEE bitsへ変換する。suffix/ASCII周囲空白/符号、NaN/Infinity、subnormal、carry、overflow/underflow、巨大exponentを扱い、一時String/任意精度Java wrapperを作らない。caller Value::F32Bits/F64Bitsは別契約でNaN payloadもそのまま保持する
- 分担・限界: rootがfloat_init.rsと独立oracle、authorがvalue.rs/tree/init連結を所有してdisjointに編集する。Cargo/fmtは全author freeze後にrootだけが実行する。rootのisolated rustc harnessでSource92結果を照合するprivate1testは成功したが、crate全体/両OS/通常Node無し/実機の成功ではない。標準library内部やregister/OS/callerの全copy消去を保証しない

## D19: Decimal exponentは単独のint32でなく結果scaleの範囲を検査する
- 背景: 初回T3実装はmetadataの整数helperをexponentへ使い、正の2147483648を拒否し、負の2147483648ではzeroのresult scale overflowを見逃した。rootは実Sourceのzeroだけを使う6条件を2fresh JVM/64MiB heap上限で測り、0e2147483648と0.0e2147483649は受理、0e-2147483648と0e2147483649は拒否することを確認した。巨大な非zero係数の確保を要求していない
- 決定: exponentはcheckedな広い整数で読み、fractional digit数から引いたresult scaleがint32へ収まることを先に検査する。target scaleへのexact rescaleとprecision予算はその後とし、zeroの符号/scaleも維持する。metadata dimensionのint32判定は変更しない
- 根拠: verification/source-decimal-bounds-t3.json。独立Rust oracleは補正前exact1testで行動失敗、補正後の重点で再検査する。BigDecimal scale ownerの追補1をT3 root4/coding累計15として数える。Source getter受理をnative実行へ広げない
- 初回compile: ValueはDropでscalarも消去するため、Textをby-value matchで取り出す書き方はE0509をproduct1箇所/test4箇所で拒否された。Dropを外さず、借用と空ownerへのtakeで同じallocationを渡す形へ補正した。compiler拒否は行動反証に数えない

## D20: structへのscalar initを黙って無視しない
- 背景: ScalarCodecはstructを受けないが、struct値を直接組み立てれば属性initを見ない経路が残る。rootが実strict Source constructorへno-init/empty-init/nonempty-initの3条件を2freshで与え、no-initだけ受理することを確認した
- 決定: DataType::Structのinit存在は空も含めcompileでInvalidPcmlとする。既存group builderへ文字列を捨てる例外を作らない。T3既存compile ownerの型別検査へ追加し、独立oracleが補正前exact1testで行動失敗することを確認した
- 根拠・後段: verification/source-struct-init-t3.json。selected programのpresent scalar initとcaller overrideの検査時点はT4 preflightで扱い、未対応initを通信後の失敗へ先送りしない。scalar/structの値とlayoutを混同せず、structをJava/JS objectへ変換するwrapperは作らない

## D21: erasureと保持量の検査を実装由来の自己計算だけにしない
- 背景: R1独立点検は0件だったが、rootはcontainer容量の旧cap1テストがmetadataだけでも拒否されて省略を見逃すこと、trimの表示結果だけでは削除tailの消去を検証しないことを確認した。固定4095の予算で空だがspareの大きなroot Vecを拒否し、Total0では固定scalar metadataも拒否する独立assertを足す
- 決定: trimの同じbyte compaction/消去を安全なprivate核へ切り出し、短くする前のinitialized Vecをそのまま検査する。旧tailが生存owner内でzeroになることと、decode側がこの核を使い同じallocationで文字列を返すことを別々に確かめる。内部の表示結果/自己計算costだけを根拠にしない
- 不採用: 最初に加えたtest allocator/生pointer観測案はcrateのforbid(unsafe_code)で10diagnosticを出してcompile拒否された。禁止を緩めず、その案を全て除去した。compiler拒否は行動反証に数えない。crate guard ownerの確認を追加探索1としてT3 root5/author0、coding累計16へ更新する
- Float補強: source-float-rounding-t3.jsonは4合成hexliteralを2freshで測り、直接binary32とbinary64経由で結果が異なるnormal/subnormalの正負を確認した。通常private unitへ追加し、二度丸めを除くという主張を数値反証できるようにした。R1後のこれらの規則/核を新規としてR2へ点検依頼する

## D22: T3の最終原文・全OS・29反証・復元を同じ検証表へ結ぶ
- 決定: 最終Linux/Windowsはpure244/client340、同36 compiled Node無し340、両feature examples/clippy、Linuxfmt/pure/workspace checkが成功した。29種類の変異は全てexact1testの行動失敗で検出し、全原文復元後に両OSの通常/Node無し重点48、両feature clippy/fmtを再成功した。R1/R2独立点検は各0件。T3の新testfnはauthor12/root integration8/private3の23
- 根拠: verification/t3-verification.jsonへ最終6原文hash、補強前Linux242/338と243/339、initial E0509/forbidunsafeと同値Clippy補正、rootの2行動反証、全変異/復元/Source表の範囲を分けて保存する。最終hashは変異前後で一致。各OS/feature/再実行/Source条件は重なり、独立coverageへ足さない
- 補足: 正規化carryはoverflow-to-infinityだけでは見逃せるため、source-float-carry-t3.jsonで正負/binary32/64の4合成条件を各2freshで確認し、既存private testへassertを加えた。これはR2後のtest補強だけでproduction演算は変更しない。29反証はcarryを消す変異と二度丸めを入れる変異をそれぞれ検出した
- 影響: root5観点/strict/秘密検査/明示stage/local commit/clean確認後にT4へ進む。T3追加探索root5/author0、coding累計16。typed入力/初期値/ScalarCodecの合格を、動的layout/必須判定/返却atomic tree/client/実機の合格へ読み替えない

## D23: 入力列・返却layout・返却容量を独立に計算する
- 背景: rootはactual ACS bundled PcmlProgram.callProgram、PcmlData/PcmlStruct.getOutputsize/toBytes、PcmlDataValues.getPcmlDataValues/checkAttributes、ServiceProgramCall.run/default属性を直読した。独自20条件をnull AS400/通信無し/strict constructorの2fresh JVMで測り、一致した。verification/source-layout-t4.json。VRMは既知の公開numericをprivate cacheへ注入し、実host能力の取得成功とはしない
- 決定: 正のoutputsizeは当該node全体の容量を上書きする。0又は未指定なら配列要素/子の寸法を足す。容量の再帰計算はVRM外の子の幅も含む原典手順を維持し、入力列/返却layoutのVRM除外と混同しない。入力offsetとoutputsize由来paddingは適用しない。親の入力引数では子usageがoutputでも値が必要になる。配列要素ごとにint参照を評価し、参照側の必要次元数だけprefixを使う
- 安全な相違: Sourceの64bit参照4294967297→1というintValue切り捨て、負寸法、0幅→32byte補完は採用しない。前者は合成case6の情報損失、後者は既定designの明示Unsupportedで、checkedな非負int32と予算を通信前に要求する。present scalar initはcaller overrideでも検査する（原典checkAttributesも初期値をconstructorで検証）。未設定の出力intに必要寸法を依存させて送信しない
- 影響: designの「VRM外nodeを送信/結果layoutから除外」は容量まで縮める意味ではないと明記する。serviceはSourceのalign既定false、integer returnの実ABI3、epccsid未指定/0の既定37を既存native service ownerへ渡す。通常programでpassby=valueは無視せずUnsupportedとし、serviceは既存Value32契約を使う。T4/T5共通numeric evaluatorと入力int snapshotだけを返却planに残し、元input ownerを保持しない

## D24: 空の動的配列へ仮のindex0を作ってinitを評価しない
- 背景: authorから、ref count0時にはdynamic lengthの評価contextが存在せず、全init検査のための仮indexは未確認の動作になると報告を受けた。rootは原典convertValue/checkAttributesを開き、byteはraw length分だけtokenを読むことを確認した。source-layout-t4へ3条件を追加し、全23条件を2freshで再測定した。static byte length1の不正initはcount参照0でもconstructor拒否、dynamic byte lengthの同じ字句とdynamic char initはconstructor受理だった
- 決定: static寸法で検査できるpresent initは空配列でも検査する。dynamic寸法のinitは実在する選択済みscalar instanceのcontextで検査し、ref count0に仮のelementを作らない。実在instanceのcaller overrideはinitの検査を迂回しない。contextが必要なCCSIDも仮の0を補完しない
- 理由 / 代替案: 全init検査のためにindex0を作る案は空配列の意味を変え、別のmissing値へ結び付ける。何も検査しない案はstatic不正initを隠す。Sourceのconstructor字句検査とnativeのresolved strict codecを区別する
- 影響: D23の「present scalar init」へ、存在するinstanceかstaticに検査できる属性かという境界を加える。T4の独立oracleは両経路を分け、空の動的配列の入力長0契約を保持する。追加原典探索はT4 root1（ゼロ配列initの生字句validation owner）として数える

## D25: 対象外nodeの非送信と、その明示initへの寸法参照を区別する
- 背景: rootはgetPcmlDataValuesの次元prefix評価から、別配列のintを参照する場合とVRM外のintを参照する場合も別経路で確かめた。source-layout-t4の最終25条件を2freshで測り、case24は別配列のint[1,3]によるbyte配列容量4、case25はVRM外int init2を参照する同胞byteの入力2/親容量6だった。初回20・追補23の観測後に追加したもので、過去の観測数は書き換えない
- 決定: metadataの参照先は、自身の必要な次元数のprefixで値を選ぶ。配列祖先identityが違ってもprefixの各target寸法を検査すれば解決できる。VRM外のnode自体を送信しないことは、その明示initによるmetadata参照を禁止する意味ではない。参照先のmissing値/負値/overflowへ既定値を作らない
- 理由 / 代替案: targetの配列identity一致やVRM有効を追加条件にすると、原典で成立する宣言を拒否する。逆に無条件で先頭要素/zeroへ落とすと異なる寸法を送る。実在contextと明示値をnumeric graphで解決する
- 影響: 独立prepare oracleへ同胞配列の異なる長さとVRM外initの2経路を追加する。今回のgetPcmlDataValues/getValueはtasksの原典アンカー内の読解で追加探索へ数えず、D24のroot1を維持する

## D26: 整数snapshotの保存域と寸法としての許容域を分ける
- 背景: 返却用planは原inputを落とす前に参照用intを保持するが、count等の入力寸法と、入力では無視するoffsetとは検査時点が違う。保存時に全intを非負int32へ落とすと、参照されないnegative i64/unsigned64やoffset専用の負値を入力不正にしてしまう
- 決定: 必要な参照targetだけをnumeric instance/index prefixで索引化し、native全整数を損失なく表せる消去ownerへ保存する。count/length/CCSID/outputsizeの評価時に非負int32域と各寸法予算を検査する。offset専用の値はT4で適用せず、返却解釈のT5で検査する。値のpublic借用を明示的にする場合もimplicit Debug/Displayは固定redactedとする
- 理由 / 代替案: 保存をu32 castにする案は切り捨て、保存時にtry_fromする案は検査時点の混同を起こす。全Value/treeを保持する案は不要な元入力の寿命を延ばす。必要intの全域保存と役割ごとのchecked変換で分ける
- 影響: 独立oracleへ通常のnegative integerとoffset-only referenceのpreflight成功を追加し、実際の入力寸法に使う同じ値の拒否と対にする。新しいprotocol原典探索は無く、D23の入力offset非適用と既存Value契約に従う

## D27: ゼロbyte構造も累積の展開作業予算へ数える
- 背景: rootは初稿を読み、各walkの局所visit検査だけでは複数引数を合計せず、空structの配列ループはbyte長が増えないため寸法予算だけでは仕事量を止めないことを確認した。authorへ差分の補正を依頼し、低いArrayElements上限で複数引数とnested空structを拒否する独立oracleを追加した。まだ実行前であり行動反証の成功とは記録しない
- 決定: 各走査の展開数をループ前にchecked admissionし、単一BudgetのArrayElementsへ累積課金する。容量/入力count/入力emitを実際に繰り返す作業はそれぞれ数える。初期値の重複allocationと同様、途中で解放した分を戻して上限を使い回さない
- 理由 / 代替案: bytesだけの上限では空の構造を抑えられず、引数ごとの上限リセットでは総作業を抑えられない。新しい巨大なlayout cacheを導入する代わりに、実際の複数pass分も保守的に課金する。公開上限値は、あらゆる形で同数の利用者要素を処理できる保証ではない
- 影響: T4の展開/保持予算とT5の返却work上限を同じ累積の意味で扱う。原典外部探索は無く、既存program::limits/architecture C4の読解内なので追加探索を増やさない

## D28: 初期値の反復字句処理へ独立したbyte作業予算を設ける
- 背景: authorは、多数のleading zeroを持つ整数initは割当無しで何度も走査でき、XML単体1MiBと展開数65536の別々の上限だけでは積の処理量が残ることを指摘した。rootはlimits/valueの実物を読み、既存TotalBytesは保持storage、CommandUnitsはCL、ExpandedValueBytesは展開値なので字句走査の単位を偽って流用しないと判断した
- 決定: 下げられるResource::PcmlInitBytesを末尾へ追加し、既定16MiBの累積init字句byte上限を設ける。ScalarCodec::initは借用文字列を走査/変換する前にそのbyte長を課金する。static検査/count/emitや参照値解決で再び処理した分も数え、解放で戻さない。Value/treeへlegacy表現やキャッシュwrapperを追加しない
- 理由 / 代替案: static init cacheだけでは動的な長さ/CCSID/配列contextをまたぐ再走査を抑え切れず、全型のcacheはこのタスクに大きな別ownerを持ち込む。明示作業予算なら割当前・走査前に止められる。16MiBはnativeの新たな保守的policyで、Sourceの能力値や性能計測ではない
- 影響: rootがauthor freeze後にlimits/valueの狭い差分と独立oracle、公開予算表を同期する。既存Resourceの番号/上限を変えず、固定配列長を新定数へ合わせる。既存limits/valueはT4対象アンカー内で、追加探索は増やさない。T3の過去の検証をこの新予算の合格に読み替えない

## D29: callerのconstructor予算を信頼せずoperationで元入力を再admitする
- 背景: rootはT6のguard Budgetへ渡る境界を点検し、InputValuesは任意の別Budgetで作れるのに、prepareは新index/frameだけを課金していたことを確認した。独立oracleでlogical1byte/spare4096のRawをTotal1023のfresh operationへ渡し、expected拒否がOkとなるexact1testの行動失敗を実測した。authorへ内部read-only照合も依頼し、同じ入口を確認した
- 決定: prepareはaffinity検査後・新metadata確保前にcrate-private readmitを呼ぶ。保持中の最終entries capacityと全Text/Raw/Decimal capacityをchecked集計してTotalへ先課金し、retained node数/depthもoperation policyへ再検査する。同Budgetだった場合も保守的に再課金する。Budget identity tokenや互換wrapperを作らず、古いconstruct時のadmissionを権限にしない
- 理由 / 代替案: 解放済みのgroup一時Vec/長期共有schemaは保持していないので数えない。T6でcallerの古いBudgetを採用するとclient policyを下げられず、guard Budgetだけでは原入力のpeak保持が素通りする。実際に保持しているownerの再admissionで閉じる
- 影響: rootの独立oracleは通常capacity1を許可し、同じ1byteのRaw/Text/Decimal各spare4096を拒否する。補正後の重点7+20は成功。最初のLinux270/client366/Node無し366を補正前の別receiptに保存し、最終sourceで両OS行列を再実行する。R1独立点検0は補正前、R2へこの規則を新規として渡す。T4 root追加探索はD24の1とD28のpublic Resource consumer/公開表の追補1で計2、author0、coding累計18

## D30: T4の最終原文・両OS・23反証・予算境界を結んで閉じる
- 決定: 最終sourceのLinux/Windowsはpure271/client367、各38 compiled実行のNode無し367、両feature examples/clippy、Linuxfmt/pure/workspace checkが成功した。変異23種類は全てexact1testの行動失敗で検出し、原文復元後に全OS行列を再成功した。独立点検R1/R2は各0件で、R2はreadmission新規規則を点検した。T4はauthor7/root20の27testfnを追加した
- 根拠: verification/t4-verification.jsonは最終6原文hash、補正前Linux270/366、独立fixture1件とClippy2件の補正、readmission実red、23変異/復元、Source25条件/2freshを分けて保存する。補強したテストは同じSource/予算条件と重なるため、独立coverageへ加算しない。全hashは変異前後で一致した
- テスト品質: count不一致のfixtureへfallback initを追加し、missing値だけで拒否されて条件省略を見逃す経路を除いた。caller overrideの初期値検査もdynamic widthで確認し、static検査だけで成功する反証にしなかった。最初のゼロbyte構造fixtureはgrammar違反の空structだったため、参照count0の子を含む非空構造へ直した。製品コードの失敗やmutation成功とは混ぜない
- 影響: strict/明示stage/秘密検査/local commit/clean後にT5へ進む。累積coding追加探索18を保持する。T5のrawを失わないatomic返却tree、T6の同guard/期限/取消、T7のcross/正式test/reviewと子05の実機は未完であり、このpure成功から推測しない
