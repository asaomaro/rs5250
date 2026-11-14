# 構造設計: SCSの本文・印字と描画

## アーキテクチャ概要
SCSを同位のpure crateとし、base/ebcdicだけの所有機能を直接使う。ryu-jsは数値の表現に限定する。全ジョブ解釈、本文と印字履歴、表示用の読み、HTML/layout、検証用I/Oを分ける。

```mermaid
flowchart LR
  Bytes[1ジョブの全byte] --> Decoder[decoder: 状態と命令]
  Ebcdic[ebcdic所有のcodec] --> Decoder
  Decoder --> Model[model: 本文とoptional paint]
  Budget[budget: 範囲・課金] --> Decoder
  Model --> Report[report_line: 表示のpure処理]
  Model --> Html[spool_html: CSS/SVGと本文]
  Report --> Html
  Base[base所有の幅・空白・font] --> Report
  Base --> Html
  Budget --> Html
  Html --> Raw[raw UTF16 HTML]
  Raw --> Example[example: 明示USV/UTF8保存]
  Example --> Native[Nodeなしnative GUI検証]
```

## コンポーネント / モジュール
- `model.rs`: LogicalPage/原版装飾、PaintRow/Glyph/Scale/Origin、ScsLimits/Resource/ScsError。値と型の所有元。serdeのnormal依存を置かない
- `text.rs`: 内部UTF16のcode-point反復/ASCII比較/escape補助/JS末尾trim。孤立unitを保持する。空白の集合はbase::whitespace、幅の表はbase::widthを使う
- `budget.rs`: private累積counterとchecked add/multiply、ensure/charge、limit error。decoderとHTMLが別instanceで同じ機構を使う
- `decoder.rs`: CodecとWarningSink、spccを保持。decodeごとのJobState/PageBuilderがcursor/SFSS/DBCS/罫線、grid/raw/legacy decor/全印字履歴を所有。1byte/2B命令の同期とEOFをここだけで判断する
- `report_line.rs`: 原版の5公開処理とPaintGlyphの内部表示。読み替えは同じrecode/displayable helperを通る。paintの占有幅はstream columns、legacyは元のwide判定を使い、両者を混同しない
- `spool_html.rs` / `assets/spool.css`: 公開meta/style、budget付きUTF16 writer、page/line/SVG/metadata/CSS state。CSSの静的構造を資産にし、7font規則はbase候補から動的に組む。baseのfont表を複製しない
- `lib.rs`: 上記公開module/所有型を入口として明示する。他crateの型/機能を袋として再輸出しない
- `tests/contracts.rs` と必要な`tests/support/`: 保存fixtureのdev serde_json変換、source再生/意図した差/paint/limits。テストロジックの内部helperを偽のpassed/ignoredテストへ分けない
- `examples/scs_html_fixture.rs`: 合成の検証用HTMLを指定先へ明示保存。Node/原版/利用者設定を使わない。例示binaryはdev serde_jsonを使ってよいがlibrary normal依存へ漏らさない
- `reference/scs-oracle/generate.mjs` / `contracts/scs`: 原版pure採取を旧環境へ隔離し、UTF16/tagged/optional/出所を保存する
- `scripts/scs-html-native.py` / `.ps1` と必要なhelper検査: 原版/新artifactのキー・DOM・boxの検証I/O。Linux gi、Windows native desktopと子限定loopback CDPを使う。通常Rust試験や製品の依存にしない

## インターフェース / データモデル
正典はdesign「インターフェース / データ構造」。構造上の不変条件は以下。

| 所有 | データ | 意味 |
|---|---|---|
| ScsDecoder instance | codec、optional pair codec、warning callback、spcc | decode間に残るのはspcc。290のpair codecは930 |
| JobState | input cursor、row/col、DBCS/SFSS/SCD/縦線とbudget | 1decodeで生成。cursorは全長検査後に命令適用 |
| PageBuilder | grid/raw/shifts/decor/history、row-slot extent | FFで閉じて交換。budgetはFFで交換しない |
| LogicalPage | 本文/原版装飾とoptional paint | 本文のoffset/検索/コピーを独立維持 |
| PaintRow | 全印字の順序と各glyph自身のraw/占有幅/倍率/起点 | 必要行ではglyph描画の唯一の真実 |
| HTML writer | 独立render budgetとVec<u16> | append/escape/数値の全経路を同じ上限へ通す |
| 呼出側 | raw HTMLの保存/アプリ監査/host I/O | libraryから環境や外部状態を読まない |

ScsLimits/Resourceはmodelにある公開設定、Budgetはその使用量だけを持つprivate機構。decoderは1decode全page、HTMLは1render全pageの累積であり相互に引き継がない。cellsは新規grid cell、glyphsは全history、decorはmark/oldglyph/rule/rowdecor/pending縦線、row slotsは各pageの必要行extent増分を課金する。出力unitの予算もFFで戻さない。縦線本数×展開行数を事前checked算術で検査する。materialized row/colの上限と、字形が端からはみ出すpaint extentは別で、倍幅glyphの末尾を32767で切り捨てない。

## 処理フロー / シーケンス
1. decode開始で入力byte予算を検査し、spcc以外のJobStateを作る。shared codecは値handleとして持ち、表を複製しない
2. 次byteを分類し、DBCSなら後続が印字域にあるときだけpairを消費する。制御/既知命令は必要長を先に検査し、不足なら未適用で尾を終了する。未知2Bは原版warn後にclass byteを再解釈する
3. 印字ではcell/row/history/decorの必要増分を先に計算・課金する。原版grid/raw/stashと、順序付きglyph historyを同じ印字経路で更新する。履歴のrawはその印字入力から直接得る
4. FF/尾flushで原版の本文とtrim/optionalを確定する。倍率/半桁/重ね字/占有幅差を持つ行には**最初から保持した全履歴**をpaintとして渡す。末尾本文の保持はD7、0xFF/不完全命令/290/fallback修正はD4/D6/D8/D10に従う
5. HTMLのshowSbcsは本文と採用glyphを走査する。paint行はsemantic本文＋paint、fallback行はreport segments＋旧glyph、罫線/SO・SIは共通という経路を一度だけ選ぶ
6. SVG文字はscaleYに応じたanchor、baseColumns幅の非zero viewport/中央と印字順を使う。描画extentに合わせsheet layoutも確保し、visual overflowだけへ依存しない。数値はsafe ryu-js、文字はraw UTF16の共通escapeで組む
7. native artifactは明示保存段だけUSV/UTF8化。検証時だけDOM probe/key送信を使い、生成HTML自身はJS/外部参照/保存状態を持たない

```mermaid
flowchart TD
  Line[1行] --> Paint{paintあり?}
  Paint -->|yes| Semantic[透明な検索/コピー本文]
  Semantic --> Ordered[全印字を順番にSVGで描く]
  Paint -->|no| Legacy[report segmentsとlegacy glyph]
  Ordered --> Shared[共通の罫線/SO・SI]
  Legacy --> Shared
  Shared --> Extent[layout extentとbudget内HTML]
```

## 設計判断
- 本文をpaintから逆算しない。原版の重ね打ち/空白/trimの意味を守りつつ、失っていた字体と印字時の占有幅を保持するため
- 現cellへの倍率追加だけでは過去のstashを救えないので、historyを最初から持つ。公開paint行は限定して通常行の既存描画を保つ
- streaming decoderを新設しない。受信recordの蓄積は後続のPrinterSession/hostserverが担い、SCSの1ジョブ境界を変えない
- decoder/rendererそれぞれで独自に資源境界や文字の置換を作らず、型・budget・text/recodeへ集約する。callbackを内部lockへ持ち込まず、sink例外を黙って飲まない
- native描画/操作はNodeなしで直接観測する。DOM文字列だけでkey/focus/clipを合格にせず、WebKitとWebView2の両方を通す。CDPは製品オプションにしない

## tasksへの申し送り
原版契約採取→crate/model/UTF16と予算→decoder/grid/paint→report pure→HTML/SVG→native検証資産→文書と親進捗→test工程の最終両OS、のserial taskにする。libや契約試験を共有し、各taskの点検/strict/local commit成功前に次へ進まない。subtaskへ割らず、同一modelに依存するlibrary内の単位として扱う。

各taskは差分を独立点検し、終わりにcrossでmodel/reading/budget/optional/SVG順序を点検する。変異はDBCS制御消費、glyph scale固定、paintと旧glyph併描、raw-only操作非露出、decor/row budget欠落、SVG height0やviewport不足、escape/UTF16置換等を実際に検出する。自前製品差分の無い最終OS実行だけのtaskはtest工程へ置きtaskcheck分母に加えない。
