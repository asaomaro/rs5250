# 決定記録

## D1: 親T9の次の領域としてSCS全公開面を調査する

- 背景: base/EBCDICとbase共有機能を完了し、親T9にはSCSが残る。ユーザーはタスクcommit後も停止しない継続を指定している
- 決定: full × autonomousのnative-scsを起こし、原版のdecoder/report-line/spool-htmlをrequirements→researchから確定する。共有基盤workを依存に持つ
- 理由 / 代替案: 未特定のSCSを既存知識だけで移植せず、ACS原典/観測、公開型と全状態・安全な実機手段を先に確認するため
- 影響: まだ製品実装へ進まない。UI結線/実プリンター操作/hostserver取得等は後続のまま保持し、local commit単位で継続する。charterは本PJに存在しない

## D2: 生成HTMLの操作も要件へ含める

- 背景: rootが原版spool-htmlを直読し、生成HTMLにCSSだけのtheme/SO・SI/読み/font/ページ操作があることを確認した。最初の内部doccheckは0件だったが、この出力も操作部品に当たる
- 決定: 原版を継承する相互作用AC-I1〜I5をrequirementsへ追加し、再度独立点検する。未確認の操作経路はresearch/testで実行確認する
- 理由 / 代替案: アプリUIを対象外とするだけでは生成HTMLの使いやすさを検証から落としてしまうため。新しい操作方針をユーザーへ問わず既存の意味を引き継ぐ
- 影響: researchでUI規範とNodeなしDOM/native検証手段を調べ、HTMLの自己完結性とフォーカス/キーボードも確認する

## D3: 既知の倍率損失を原版互換として固定せず、追加の印字履歴を設計する

- 背景: rootの原版実行と内部追跡で、SFSSの横2倍/縦倍率がLogicalPageに残らず、字形と末尾占有が復元不能と判明した。設計の事前対抗レビューもcellへのscale追加だけではstash/半桁/上書きの旧倍率を救えないと反証した
- 決定: `lines/raw/shifts/decor` の既存本文契約を残しながら、scaled行の全印字を順序付きoptional paintとして持つ追加modelをdesignで具体化する。paintを採用する描画は旧glyphと二重描画しない。row全履歴を内部保持し、rawは各glyph自身、SBCS/DBCSの基礎占有幅と横/縦倍率・縦基準点・描画extentを失わない
- 理由 / 代替案: 原版baselineだけを先に完成させ既知損失を後回しにする案Aより、構造を直す案BがACS優先に整合する。本文と描画の役割を分ければ、検索/コピーの既存値を保って失われた描画情報を保持できる
- 影響: HTMLと後続の画面/PDFは同じpaint意味を使う。縦基準点はACSの実クラス/BufferedImageとnative CSS/SVGのprototypeで検証し、未確定のまま承認しない。全ACS書式をこのworkへ広げず、原版未対応は明記する

## D4: 過去の0xFF無視を撤回し、原典と複数観測に従う

- 背景: 原版scs.tsの0xFF無視はコメント自身が未確認と明記していた。rootのACS JPS parserはC1 FF C2から空白を含む3文字を返し、別JPS描画も3文字分進んだ。原版はAB/cols2となった
- 決定: SBCS印字中の0xFFを無視する過去判断を新Rustでは採用せず、確認したJPSの空白1桁として扱う。raw byteは保持し、DBCS pairの中のFFとは別に扱う。元の結果もfixtureへ保存する
- 理由 / 代替案: 未確認の古い判断より原典/複数実行が上位であり、無視は後続の字の位置を変えるため。jpsUse未指定だった初回probeは別変換経路なので根拠に使わない
- 影響: 原版との意図した差を専用契約で検証する。ACSを紙に出した結果や全CCSID/全設定の一致とは主張せず、確認した設定を記す

## D5: 原版HTMLの重ね字切替差を修正対象にする

- 背景: rootが合成latin本文a/raw81と重ね字a/raw81を生成し、HTML出力・実WebKit・実WebView2で重ね字が初期状態から反対読みｱに固定されることを確認した
- 決定: 本文と同じ現在選択に従って重ね字/paintのSBCSを読み直す描画を設計し、旧HTMLの結果を参照履歴として残す
- 理由 / 代替案: 同じ論理ページを画面とHTMLで扱う目的に反し、rawを持つのに選択を反映しないため。原版HTMLのbyte一致を理由にこの差を正しい仕様としない
- 影響: 原版HTMLとの比較は意図した変更箇所を分け、native操作で本文/重ね字/paintが一緒に切り替わることを確認する

## D6: DBCS途中の制御を後続byteとして食わず、不完全命令を途中適用しない

- 背景: 原版はDBCS先頭が40以上なら後続byteを無条件消費し、SO45/FF/C1/SI/FFから改ページを失う。rootの実ACSは同入力で空の2ページを確定し描画も2ページを認識した。TRN長さ4にbody2byteだけの入力はACSがremaining4で止まり未完TRNを適用しない
- 決定: DBCS後続が40未満なら未完成の先頭だけを捨て、制御を次に解釈する。命令の必要byteが不足していればその命令を適用せず、処理済みの本文は保持して終了する
- 理由 / 代替案: 破損入力で同期や改ページを失わず、実ACSのcheckLength/printable分割に従うため。原版の部分TRNや不完全SFSSの途中更新を正しい契約として持ち込まない
- 影響: 原版結果とACS結果を別に保存し、全EOF位置・DBCS後続制御の回帰を加える。通常の有効な入力の契約とは区別する

## D7: ACSが本文を捨てる確認済みの経路には合わせない

- 背景: rootのACSコアはFFなしC1をpending commandに保持する一方、completed0/Printable.NO_SUCH_PAGE=1で描画対象にせず、close原典もpendingをpageへ積まない。SBCS37のSO内C1C2/C4C5/C6C7はどれも同じU+000Eへ写り、元の別々の文字を保持しない
- 決定: FF後/FFなしの処理済み本文を末尾pageとして残す原版の方針を維持する。純SBCSの37/273ではSO/SIを無操作とし元のSBCS文字を保持する。DBCSがあるfamilyのSO/SIとは区別する
- 理由 / 代替案: ACSと原版の単なる相違ではなく、異なる入力文字や末尾本文の情報が実コアで失われることを観測したため、AGENTSの情報損失例外を適用する。紙への実印刷を観測したと誤記しない
- 影響: 例外を明示した合成fixtureとACSコア事実を残す。全ACS印刷書式や全設定の一致を主張しない

## D8: SCSの290選択でもDBCSを読めるようにする

- 背景: 正しいACS設定SESSION_CODE_PAGE930/codePageKey KEY_JAPAN_KATAKANAではCodePage.getCodePage=290となり、SO4579/SIから機(U+6A5F)を復号する。原版codec290はSBCSだけなのでSCSがこれを再現しない。rootは290/930のSBCS全256byteが同じことも確認した
- 決定: SCSの290ではSBCSを290のまま、DBCS pairを930の表から扱う。ebcdicのpure290 codec自体は変えず、SCSのdevice文脈で組み合わせる。1027は原版の純SBCS入力として保持する
- 理由 / 代替案: ACSの有効な設定を、現在のcodec構造を理由に拒まないため。裸のSESSION_CODE_PAGE1027/key USは有効ACS設定の根拠にならず、初回のそのprobe結果を1027の正典へ使わない
- 影響: 290のSO/SIは原版との修正差。legacy aliasは引き続きcodec canonical化し、ACS UI設定としての支持とは区別する

## D9: native SVGの実測条件を構造へ反映する

- 背景: 両OS実WebViewで縦拡大のfont-top/baseline基準を測り、SVG fill-box方式と高さ0のpercentage中央はWebKitで成立しないと判明した。またvisual overflowだけではpaper scroll領域が増えない
- 決定: sY>1はtext-top anchor/text-before-edge、sY<=1はbaseline anchor/alphabeticを使い、SVG viewportをbaseColumns ch×1emとしてx50%で中央に置く。印字extentを別に持ち、sheetのlayout幅/高さも確保する
- 理由 / 代替案: JSにfont寸法を依存させず、両native engineで確認した規則を使うため。fontやエンジンの違いを固定pxや未実測のtransform-boxで埋めない
- 影響: HTMLと後続consumerの描画仕様を共有する。native試験は全候補/基準点/extentとclipを確認し、全fontのpixel同一とは主張しない

## D10: 日本語DBCSの未定義pair表示を実ACSへ合わせる

- 背景: rootがCodePage::fakeDisplayDBCharの原典を確認し、未定義U+FFFDはJapan時U+30FBへ写すことを直読した。実JPS parserも930のSO C1C2 SIからU+30FBを返した。原版はcodecのU+FFFDをそのまま出し、report-lineで半角空白へ落としていた
- 決定: SCSの日本語DBCS familyでpairの復号結果U+FFFDを表示用U+30FBへ変える。ebcdicの一般codec自体の戻り値は変えず、SCSの表示文脈で処理する
- 理由 / 代替案: 原版のコメントや表示近似より実ACSの表示と2桁占有が上位であるため。DBCS途中制御の先頭廃棄（D6）は未定義の完全pairとは区別する
- 影響: 未定義pairの原版値と修正後を契約で区別し、paintでも印字時columns2を保持する

## D11: 対抗レビューの資源増幅とraw-only読み差を閉じる

- 背景: 設計対抗レビューround1でshould2。glyph/cellだけでは縦罫線増幅やSO/SI/空行storageを課金できず、本文だけの読み差判定では半幅raw-only glyphを操作できない。rootも半幅a/raw81の原版HTMLにreading checkboxが無いことを実行確認した
- 決定: deco record/row slotの明示累積予算と課金単位を追加し、掛算を含め確保前に検査する。読み差は本文、描くlegacy glyph、採用paintを含めて判定する
- 理由 / 代替案: 『上限を守る』という方針だけでは実装できず、文字が無い入力でも確保が増えるため。対象がraw-onlyでも選択操作を露出する必要がある
- 影響: 小予算の縦線/横線/mark/疎な行の反例と、raw-only glyph/paintの初期選択/同期を試験へ加え、設計を再点検する

## D12: 共有空白と予算を一元化して構造設計へ進む

- 背景: SCSの末尾trimもECMAScript空白であり、既存baseのprivate whitespaceと同じ集合を使う。decoder/rendererの資源とpaint/本文の協調は複数moduleをまたぐ
- 決定: base whitespaceのmodule/関数だけをpublicにして集合は変更せず、SCSではprivate budget moduleを共有する。design承認後architectureを挟み、単一model/課金境界と描画経路を固める
- 理由 / 代替案: 空白表や資源カウンタをdecoder/rendererごと複製せず、BOM/NEL・装飾増幅・本文とpaintの乖離を防ぐため。内部doccheck round2のnitは1decodeと1renderの累積単位を分けて解消した
- 影響: research A4/A6にwhitespace/budgetを追記し、タスク対象を具体化する。設計対抗review round2は0件。外部一次資料はrootの確認だけに基づく

## D13: SCS内のserial taskと最終testの境界を固定する

- 背景: decoder/report/rendererは同じmodelとlib/fixtureを共有し、独立なsubtaskより段階commitが適する。検証用exampleもNodeなしで実機/HTMLを確認する入口になる
- 決定: T1〜T7をタスク別に実装・独立点検・local commitし、T8だけtest工程で消化する。T8未チェックでcoding承認してよく、taskcheck分母には含めない。examplesはdecoderのstdin検証と固定合成HTML保存に限定する
- 理由 / 代替案: 未検証のCLIやfake passed/ignored helperを増やさず、検証を再現可能な成果物へ接続し、タスク境界を混ぜないため
- 影響: 新しいHTML検証をsmokeCommandsへ追加し、両OSでexamplesもbuildする。全体移行の完了とは区別し、T8成功前のSCS完了宣言はしない

## D14: wide継続桁への再印字もpaintの対象にする

- 背景: T1の原版契約にはwide継続桁の上書きがある。stashは継続の空cellをglyphにしないので、legacy decor.glyphsの有無だけでpaintを選ぶと印字区間の重なりを見落とす
- 決定: paint判定の再印字は、その行の過去の最大印字右端より前へ来る印字を含める。描画区間の全履歴走査はせず最大右端で保守的に判定し、全履歴を順序通り保持する既存方針を具体化する
- 理由 / 代替案: D3の『本文から印字を復元しない』構造を、旧decorが作られない上書きにも適用するため。偽陰性より少し多いpaint行を許し、二乗の履歴走査を避ける
- 影響: designの必要行判定を明記し、継続桁上書きの独立契約/二重描画試験へ含める。task対象外の探索は行っていない


## D15: 公開paintの妥当性をextent計算の入口で検証する

- 背景: T2の公開modelは呼出側が直接組み立てられ、decoder由来に限らない。HTMLだけで検査するとpureなextent利用側との受理境界が分かれる
- 決定: paint_extentはResultを返し、有限非負x、1code pointまたは孤立unitのtext、DBCS glyphにrawを付けないこと、行と本文/page.rowsの対応、scaleYとoriginの標準対応を検証する。scaleYがDoubleならFontTop、それ以外はBaselineとする。右端と行別scaleを返し、32767で描画末尾を切らない
- 理由 / 代替案: designのInvalidPaintとD9の縦基準を共通入口で守り、後続HTMLや利用側が無効なpaintから別々の幾何を作らないため。paint無しのlegacy modelへ新しい数値制約は追加しない
- 影響: T2のmodel検査と後続HTMLが同じ境界を使う。暫定的なprivate text/budgetの未使用警告は後続consumer待ちの理由を局所コメントに残し、公開APIをlint対策のため増やさない


## D16: EOFを一括除外せずACSの境界と次ジョブの状態で全件検証する

- 背景: T3で原版fixtureのintentional_correction1183件中1132件が全commandのEOF切断であると確認した。修正差scopeを丸ごと除くと全EOFの受け入れ基準を実証できない
- 決定: rootが実ACSへ全1132入力を別起動2回で当て、remainingLength/SPCCと確定prefixを別保存し、処理済み本文と次job sentinelの全page期待値へ接続する。通常試験はこの独立契約を再生しNode/ACSを起動しない
- 理由 / 代替案: 原版の途中TRN適用やRust実装自身の判定を期待値の根拠へ循環させないため。ACSの6件のbounds例外は事実として残すがD6/D7の安全な末尾処理を覆さない
- 影響: T3でeof-corrections.jsonとeof-probe.mdを追加し、元のfixtureも維持する。全1132件の本文/optional/次job状態を検証し、少数の既知差targetだけでEOF検証済みとはしない


## D17: SFSS長さ2は縦peekを行わず通常の縦倍率へ戻す

- 背景: T3のrootによる原典再照合で、SFSS長さ2では横byteだけを参照し縦は0を渡す実ACSの分岐を再確認した。初版Rustは長さ2でも次の縦候補byteを読み、20なら縦2倍へしていた。既存の横peek targetは次byteがC1なので通常倍率となり検出できなかった
- 決定: 長さ2は横peekのみを必須とし縦はNormal、長さ3だけ縦もpeek、長さ4は両byteを消費する。直前の縦拡大も長さ2でNormalへ戻す
- 理由 / 代替案: rootの実ACSでも2B FD 02 02 20 20 C1はsx2/sy1、先に縦2倍Aを打った後の長さ2に続くBはsx1/sy1で、過去のAの拡大は残ることを確認したため。既存期待値を変えるのでなく、誤った追加peekを区別する入力を足す
- 影響: designの長さ別peek規則を具体化し、独立修正targetを37件236checksから39件262checksへ拡張する。初版の誤動作は採用せず、最終試験では新targetを含める


## D18: 予算はtrim後の実出力と複合確保前の必要量に一致させる

- 背景: T3のroot照合で、初版は末尾trim前のgrid長をOutputTextUnitsへ課金し、縦線展開では新規RowDecorの予算を調べる前に行storageを伸ばしていた
- 決定: 行の最終非空白unitまでの長さを確保前に数え、出力するunitだけをconfigured limitへchecked課金する。put/縦線/cells/decorは全必要資源のensureを済ませてからstorageを確保する。原版の無確保な範囲外移動は保持し、実体化する行は固定32767と累積RowSlotsの両方を守る
- 理由 / 代替案: 文字数0の結果を予算0で拒否せず、装飾不足を検出する前に疎な遠方行を確保しないため。終端まで一度joinしてからtrimする中間確保も不要になる
- 影響: 空白/末尾空白/FF累積の境界試験、拒否後のrows.capacity==0のprivate試験、trim前課金とpreflight除去の変異を追加検証する。typed errorのlimitは実際の設定値または固定行上限を示す


## D19: line_has_altのreadingは原版の型どおり必須にする

- 背景: 原版lineHasAltはSbcsReading必須だが、JS実行時にはundefinedも渡せてelse側のLatinへ進む。T1はその17観測を既にjs_observationへ分けており、正規契約691件には含めていない
- 決定: Rust line_has_altはSbcsReading必須、rawはOptionのままとする。report_line_segs/over_glyph_viewだけがOption<SbcsReading>で『読み替えなし』を表す。JSの型外呼出しの互換は親T13のFFI境界に残す
- 理由 / 代替案: 同じOption::Noneへ関数ごとに『Latin』『読み替えなし』という意味を与えず、原版の公開型で閉じたRust APIを保つため。型外観測は捨てず保存する
- 影響: T4の全original_replay691件は変更なく再生できる。原版のJS型外38件を通常Rust型へ無理に拡張しない


## D20: T5の内部recode共有へ対象を1ファイル広げる

- 背景: HTMLで巨大legacy glyphのalternate表示を作るとき、public over_glyph_viewを再度呼ぶと既に持つ巨大本文を再cloneしてから捨てる。architectureはrecode共用を定めていたが、T5の対象ファイル列挙にreport_line.rsが欠けていた
- 決定: report_line::recodeをpub(crate)にして同じ表示規則をHTMLから共有し、T5で使うpaint viewの暫定dead_code許可も外す。外部公開APIは広げない。T5対象へreport_line.rsを追記する
- 理由 / 代替案: 巨大文字列の不要な複製と表示規則の別実装を避けるため。必要な内部可視性調整は既存のautonomous許可範囲で進め、ユーザー確認は挟まない
- 影響: T5の想定対象の漏れとしてcodingのunplanned_lookupsを1件計上する。serialのtask順/commit境界は変えず、独立点検にも追加の1行を含める


## D21: 縦倍率で行送りの格子自体を変えないことをACSで再確認する

- 背景: T5の複数行artifactで縦2倍字が次行へ重なり得るため、行の高さを倍率で拡張すべきかrootが一次資料を追加確認した。従来アンカーのJPSStateに加え、JPSLineFeed/JPSVerticalPositionをjavapで直接開いた
- 決定: 各行のbaseline間隔は従来の格子を保ち、縦倍率はglyphのみに掛ける。紙の最下端だけはpaint extentと余白でlayoutへ予約する
- 理由 / 代替案: 実ACSの相対改行はgetLineAdvanceを使い、setFontのheight scaleとは独立である。C1 NL C2とSFSS縦2倍 C1 NL C2は両方render_y60、後者のinkだけ下へ伸びた。行ごと拡張すると印字位置がACSと変わる
- 影響: D9の構造を維持し、追加の原典探索1件をT5の未計画探索へ加える。work累計unplanned_lookupsはD20と合わせて2。acs-evidenceへ両入力の数値を保存し、独占コード/コメントは保存しない


## D22: native radio移動後もフォーカス枠を維持するCSS fallbackを置く

- 背景: rootが生成HTML初版をGTK WebKitで操作すると、ArrowRightでactiveElementは次のradioへ移るが、新しいradioの:focus-visibleはfalseとなりfont/pageの可視labelから枠が消えた。初期focusや同じradioに留まる操作ではtrueだった
- 決定: focus-visible専用にせずfocusのfallbackでも対応する可視labelへoutlineを出す。cyclic font/SO・SIは次候補label、theme/reading/pageは自身のlabelへ結び付ける
- 理由 / 代替案: 同じ実WebViewで測定copyだけを:focusに置き換える比較を行い、全12のfocused stateで可視labelのoutlineOffset2pxを維持できた。JSでmodalityを管理せず、mouse focusでも枠を表示する許容可能なCSS差として扱う
- 影響: T5のfocus helperと独立期待値を更新する。T6正式probeではactiveElementだけで合格にせず、対応する可視labelのoutlineも検査する。初版のフォーカス枠を検証済みとしない


## D23: HTMLの巨大文字列は借用とexact出力量の先行検査で扱う

- 背景: D20のrecode共有に加え、legacy glyphの可視化や幅の判定でもpublic関数の所有Vecを毎回作ると、予算を拒否する前の巨大cloneが残る。本文はescape/alternate/spanにより入力unit数だけでは出力量が分からない
- 決定: report_line内のdisplayable_slice/wide/recodeをcrate内で共有し、既存public displayable_charは同じ判定から所有Vecを返す。HTMLのlegacy glyphは可視sliceを借用して直接escapeし、本文は小さなcodepointごとの共通report処理でexact出力量をchecked算定してから全行の区間を確保する
- 理由 / 代替案: 表示規則をHTMLへ複製せず、入力unit数を単に上限扱いして安全な出力まで拒否したり、巨大clone後に予算を調べたりしないため。内部可視性は既に対象追加したreport_line.rsへ閉じ、外部APIを増やさない
- 影響: T4の全691契約も再実行して既存意味を維持する。HTMLのescape/制御先頭/長い本文/小予算/累積を独立に検証し、T5点検へ内部helper差分も含める


## D24: nativeケースを独立した合成artifactとして生成する

- 背景: T5のmain artifactには通常行とpaintがあるが、旧形式glyphだけの行やraw-only単独帳票の操作露出を個別に実証できない。T6の必要ケースを作るには既存exampleの合成データ選択を増やす必要がある
- 決定: exampleの既定出力と明示output pathを保ちつつ、任意の固定fixture名でmain/旧glyphだけ/raw paintだけを生成できるようにする。mainには旧形式との混在と白紙も含める。実機/利用者設定は一切使わない
- 理由 / 代替案: browser側で期待markupを捏造せず、同じRust rendererの実出力を両nativeへ当てるため。raw-only checkboxと旧wide箱のclipは他の本文があるartifactだけでは立証できない
- 影響: T6対象へexampleを追加し、対象不足1件としてwork累計unplanned_lookupsを3にする。CLIの正常/異常/決定性も検証し、T5の製品API自体は変えない

## D25: paired native probeの判断と期待値を共有する

- 背景: Linux PythonとWindows PowerShellが同じ帳票を操作する。元のpaired-artifact-sync条項は判断/データの複製を避けることを求めている。T5でwindowがblurした1測定は不成立で、activeElementだけではfocusの成立を示せなかった
- 決定: scripts/scs-html-native-probe.jsに合成ケースの順序/期待値/DOM幾何・selection・print CSSの検査を置き、両OSのwrapperは所有process/windowとtrusted native key/clickの送信を担当する。測定JSはWebViewへだけ注入し、製品HTML/Nodeへは依存させない。開始前/各stepでdocument.hasFocusを検査する
- 理由 / 代替案: 複製された判定の片側だけを直す事故を防ぎ、不成立のnativeイベントを製品欠陥や成功に混ぜないため。printは実stylesheetのmediaを検証時だけ有効化してcomputed styleを確認し、OS印刷/PDF/実紙の検証とは呼ばない
- 影響: T6対象に共有JSを加え、両wrapperが同じaction count/fixture結果を返す。scriptのfocus setupと実native key/clickを区別し、Node無しPATH/子だけdebug/秘密除去/期限/回収を維持する


## D26: 有効なSBCS幅差の実測を追加タスクで修正する

- 背景: T6の予定3case/71stepは両OSで成功したが、rootの追加合成観測でCCSID37のB5（U+00A7）を200字並べた有効ジョブでは、glyphはstreamの1桁で描かれる一方、透明本文の.wが2桁のflowを残すことを確認した。GTK標準候補でnominal sheet1626pxに対しsemantic3200px/paper scroll3226px、選択文字列は200字だった
- 決定: T6-1をT6とT7の間へ追加し、透明本文が可視paintより余分にscroll領域を広げないようにする。本文200字の選択値・可視glyph位置・行baselineを失わず、CSS候補を実nativeで比較してから採用する。既存T6の検証資産は先に1taskとしてcommitする
- 理由 / 代替案: 透明本文から文字を削ったり表示glyphを本文のUnicode幅へ戻したりせず、本文と印字の役割を保ってflowだけを制限するため。元の3合成caseだけの成功でこの幅差まで検証済みとはしない
- 影響: coding対象は原T1〜T7にT6-1が1件増え、coding完了数/独立taskcheckは8件になる。T8は引き続きtest工程のみ。既知のsemantic CSS/HTML/nativeアンカーへ新taskを立て、未確認の修正を成功として記録しない


## D27: 連続smoke後のnative起動は開始前だけ実クリックで補強する

- 背景: T6の両OS単独実行は全71stepが成功したが、aidev smokeで既存5起動/終了の直後にGTK probeを始める経路では、step-1のdocument.hasFocusが取得できず正しく失敗した。表示上のactiveElementだけでは合格にしなかった
- 決定: 所有XidをXRaiseWindowで前面化し、開始前のfocus gateで通常の取得が数回続けて失敗したときだけ、所有WebViewの空白(5,5)へtrusted native clickを1回送る。initialize前のsetupとし、途中stepのactiveElementや操作counterを変えるクリックはしない
- 理由 / 代替案: document.hasFocusを偽装せず実native経路で有効化し、単に長いsleepで失敗を隠さないため。後続の初期snapshotが全control初期値を確認するので、setupが利用者操作を先取りしないことも検査する
- 影響: Linux wrapperだけを限定修正し、開始前1click/step0無clickの非GUI mockを確認した。修正後のaidev smokeは既存5caseとSCS3case/71stepの2commandとも成功。独立taskcheckのround2へ渡し、T6完了前に記録する


## D28: 透明本文のflowだけをsheet内へ制限する

- 背景: D26の200字SBCS入力を実GTKで比較した。追加CSS前はsheet幅1626/scroll3200、paper scroll3226だった。候補追加後はsheet幅1626/scroll1626、paper scroll1652へ収まり、line height17.546875、SVG baselineの行内Y13、glyph上端Y1、glyph200、SelectionのUTF16長200はすべて同じだった
- 決定: semanticのcolor:transparentを保ち、display:inline-block/max-width:100%/overflow:hidden/vertical-align:topを加える。可視paintの座標/幅/倍率や本文の文字列は変えず、透明本文の余分なoverflowを親scrollへ伝えない
- 理由 / 代替案: 本文を消す/字を狭いUnicodeへ置換する/可視glyphを誤った2桁へ戻すことなく、既存コピー値と行baselineを保ってflowだけを制限できることを実測したため。新native fourth caseは修正前にsemantic_sheet_overflowで正しく失敗した
- 影響: T6-1でCSSと回帰/共通native caseを実装する。width-mismatchはSBCS37なのでカナ英の切替なし・7font候補の1readingで検証し、元の3case/71stepも維持する。採用後の全4case両OS確認を完了条件とする


## D29: 両OSのnative検証集合を共有して片側だけのcase脱落を検出する

- 背景: T7 commit後のcross点検で、4case集合がPython/PowerShell/共有JSに複製され、片側loopからcaseを落としてもそのwrapperが成功できるshould指摘を受けた
- 決定: T7-1を追加し、ケース集合と期待step数を両wrapper/共有probeの共通資産から採り、集合の不整合を成功扱いにしない。製品HTMLは変えない
- 理由 / 代替案: 個別case内の十分なassertだけではOS間の実行集合一致を保証できず、paired-artifact-syncのデータ共有原則に従うため
- 影響: 修正を独立点検し、両native実操作と変異検出を行いlocal commit後、残るcross round2からT8へ進む。既知アンカー内の追加taskであり未計画探索累計3を維持する


## D30: SCSをローカル着地し親の次領域へ継続する

- 背景: 最終T8とreviewを通過し、各製品taskは既に独立commitで保存済み。remoteも別のlocal default branchも無く、既定branchへの着地比較やPR作成はできない
- 決定: feature/native-server-foundationへ工程記録と親T9完了を同じlocal deliver commitに保存する。製品規模は本work開始前719c9a4からの非.aidev差分を累計計測する。中間push/PRを作らず、そのまま親T10の追加workへ進む
- 理由 / 代替案: タスク別commit履歴を保持し最後にまとめてpushするユーザー指示と、各work完了では停止しない指示がaidev既定の終端に優先するため。既にdefaultへmergeされた事後記録ではないので本workの製品規模を計上する
- 影響: 人間のPRレビューは未実施。macOS/実紙/OS clipboard/IME/アプリ結線/TS FFIは親に残し、親全体の完了承認は行わない。backlog directory/出自は無く、親tasks/decisionsを台帳として同期する


## D31: 継承した原版条項と移行先の条項IDを区別する

- 背景: review承認CLIがpaired-artifact-syncというidは移行先に未登録と警告した。指摘の共有規則そのものはAGENTSが継承する移行元条項を直読した根拠である
- 決定: 内容と原版参照を残し、local集計タグはconv:-へ訂正する。未登録idの違反として効果集計へ混ぜない
- 理由 / 代替案: 原版の条項registryを自動複写して移行先で検証済みにする根拠はなく、条項idはこのPJのregistryを指すため
- 影響: 指摘件数・修正・独立点検・試験の結果は不変。工程記録の出所表現だけを修正する

## D32: 旧Node互換の採用判断を新規ユーザー方針で置き換える
- 背景: 2026-11-15ユーザー指示で、旧Node版互換・本体内移行は不要、新規利用者向けでよいと確定した
- 決定: 本workの旧公開API/JS型/保存形式/旧Vue bootstrapへの一致を要求した判断は撤回する。最新native仕様と検証は `20261115-native-fresh-install` のdesign/decisions/task-resultsを参照する
- 理由 / 代替案: 最新のユーザー方針が過去判断に優先する。ACS/実機のwire・文字変換・印字と安全の事実は維持するが、旧表現を受理するadapterや自動移行を本体へ残す根拠にはしない
- 影響: ここまでの検証件数と観測は当時の履歴として残す。現行API/通常試験/GUIの合格をこの旧件数だけで主張しない。必要なconverterは別プログラムであり今回は作らない
