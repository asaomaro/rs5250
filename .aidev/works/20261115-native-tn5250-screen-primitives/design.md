# 仕様: TN5250画面の共有型・属性・参照・検証

## 概要
既存ts5250-tn5250へscreen領域を追加する。raw UTF16と全画面型、属性/sentinel、借用ScreenViewからの参照/検索、欄入力検証と自己点検、列区切り抽出を実装する。通常依存は既存base/ebcdic/ryu-jsから増やさず、JSONは合成契約/試験用入口だけとする。

## 設計方針
D2のraw model＋検査済みborrow viewで、入力総量/秘匿/幾何を一度検査する。独立ScreenLimits/ScreenErrorを持ち、既存WireLimits/Resource/WireErrorは変更しない。Rust Stringを画面文字の正典にしない。ACSによる事実はD3/D4の情報保持例外・層の違いとともに扱い、原版との違いを保存manifestで明示する。

## 対象範囲
- 新 `crates/tn5250/src/screen/{mod,types,limits,error,attributes,sentinel,search,validation,column_separator}.rs` と必要なprivate helper/data
- 既存lib.rsにpub mod screen。UTF16 helperの追加は必要時text.rsへ狭く足し、base所有typeは再輸出しない
- 新 `contracts/tn5250-screen/`、`reference/tn5250-screen-oracle/`、crate tests、必要な `examples/screen_probe.rs`、互換文書、親T10進捗
- 可変buffer/datastream/編集/HTML/Sessionを追加しない

## 依拠する既存の事実
- research F1/A1: original-type-inventoryの20宣言/117memberとtypes.ts、全optionalとraw文字
- research F2/F3/F9、A2/A3/A6: attributes/sentinel/separator本体、actualPS/ScreenTextと数値観測
- research F4/F5/F12、A4: search全helper、actualFFT/PSの通常/SO/逆順/例外と独立原版比較
- research F6/F7/F8/F14、A5: field-validateの段階、actualField文字分類/自己点検rawと準備後
- research F10/F11/F13、A7/A8: Rust既存API/依存、原版指紋、snapshot公開秘匿、両native/compiled回帰

## インターフェース / データ構造
### 型と秘匿
`screen::types`に原版20宣言をRustの閉じたenum/structで対応させる。ScreenColor/CellKind/FieldAdjust/ContinuedPart/DbcsFieldType/SelfCheckKind/GuiSelectionKindと関連全struct、補助Rect/Position等を明示する。各117memberは対応表で元名→Rust名/型/optional/意味を1対1で示す。`char`というmemberは`text:Utf16`等へ名前を変えてよいが対応を隠さない。byte/u16 FFWは整数、一般座標/length/index/countはusize、host定数の型は既存ownerと揃える。

文字は既存`Utf16=Vec<u16>`。optionalは原則Option（falseと未指定、空と未指定を失わない）。列挙済みunion以外の未知文字列/任意number/prototypeはJS観測へ分ける。modelのCloneは可、Debugは内容ではなく個数/種別/位置/有無だけにし、sessionId/systemMessage/Cell文字/Field値/GUI本文/曖昧候補nearを出さない。

公開snapshotは秘密を既にmaskした表現である。ScreenView構築時、hidden Field.valueが非empty、nonDisplay Cellに空白以外の文字またはrawByteがある場合はInvalidModelで拒否する。so/si/attrセルは原版の公開生成規則として対応表に記すが、viewが見た目を独自再構築しない。keep/dead等のmetadataは保持。後続bufferはF13のmask処理を所有する。検査済viewを外部raw秘密bufferの代用にしない。

### 上限と検査済みview
`ScreenLimits`はCopyの明示設定。ゼロも有効で、計数はlogicalでありallocator capacity上限ではない。各sum/productはchecked、入力のclone/出力確保前に検査する。

| field | default | 意味 |
|---|---:|---|
| max_cells | 65536 | geometry rows*colsと保持Cell総数をそれぞれ検査 |
| max_rows | 4096 | geometry rowsと保持row配列数 |
| max_fields | 4096 | snapshot.fields |
| max_gui_items | 16384 | 全GUI集合＋choice/holes/title等の固定構造を総計 |
| max_text_units | 1048576 | snapshot全textとfield/current入力等の処理境界での総UTF16 |
| max_query_units | 65536 | query/label/fieldIDの借用入力 |
| max_output_units | 1048576 | 1callの生成UTF16/ID/エラー候補nearの総量 |
| max_matches | 65536 | 1callの一致位置/候補/run総数 |
| max_work_units | 16777216 | 比較/走査等の論理処理量。実CPU時間の上限とはしない |

`ScreenView::new(&ScreenSnapshot,ScreenLimits)->Result<ScreenView,ScreenError>`はgeometry rows/cols>0、積、保持全row/cell/text/field/GUI/秘密表現を借用で検査する。欠けたrows/短いcellsは許容しscreenTextがspaceで埋める。余ったrows/cellsも総量へ含め、文字検索ではgeometry外を使わない。fieldの位置不正は元helperのskip/Noneを保ち、index0/同番号/同位置の合成値を勝手に並べ替えたり重複排除しない。usize加算overflowはInvalidModel/Limitで拒否する。viewのimmutable borrow中はsnapshotを変更できない。viewはborrowとlimitsだけを保持し新たな巨大copyを持たない。

`ScreenError::{Base(As400Error),LimitExceeded{resource,limit},InvalidModel{field:staticstr},Ambiguous{kind:MatchKind,candidates:Vec<MatchCandidate>}}`。base ErrorCode/As400Errorは所有元から直接使う。ScreenResourceはscreen専用閉集合。Debug/Displayにquery/value/候補本文を出さず、Ambiguousの構造値は明示的に参照できる。原版message全体とRustの秘匿した診断はintentional API差として分類する。codeはLimit/InvalidModelをProtocolError、Ambiguousは識別可能な独自variant、FieldTypeはBase(FieldType)で保つ。

### 属性とsentinel
`decode_attribute(u8)->AttrProps`はCopy値を返す。20..3Fは32表、他は既定20。CS/反転/下線/点滅/非表示は原版表と一致。hidden色はD3の測定済み情報保持例外（2F red/37 yellow/3F blue）として保持し、actualACSのgreenを隠して同値扱いしない。元のmutable参照同一性はRust型外。

sentinelはraw UTF16の先頭codepointを調べる。`raw_sentinel(u8)`/`attr_sentinel(u8)`はDC00+byte、属性判定はDC20..DC3F、生判定はDC00..DCFF。`sentinel_byte`/`attr_sentinel_byte`は認識できた場合のOption<u8>。元の任意文字から負値等を出す呼出はJS-onlyに分ける。`split_lead(&[u16])->Option<Utf16>`は先頭BMP（孤立unit含む）に100000を足し、補助面はNone。`split_lead_char`は認識した先頭から元u16を返す。split tail=F0000、keep narrow=F0100+index/ wide=F700+index（u8 index）。各判定/復元は先頭codepointだけを使う。`strip_sentinels(input,limits)`はrawだけをspaceへし、それ以外の元unit列を保つ。valid pairのlow unitをrawと誤判定しない。keepWideはPUAにあるため任意の外字へ無条件適用せず、hidden編集contextだけで解釈する。sentinelの生成/判定自体は固定長なので巨大入力をcloneしない。

### 参照と検索
geometryの`screen_length/pos_to_row_col/row_col_to_pos`はcheckedで、位置0/範囲外はNone。一般正整数geometryは上限内で扱う（既存terminal_type::ScreenSizeと同名型を混ぜない）。`field_id`はf{row}c{col}のASCII、`field_start`は位置変換、`is_input_field`は!protectedのみ。

ScreenViewから`field_at/field_by_id/next_input_field/prev_input_field/tab_position/backtab_position/progression_target/progression_number_of/progression_stuck/screen_text/find_all_text/field_after_label/field_in_row_with`を提供する。Result<Option<&Field>>/Result<Option<usize>>等でtyped上限失敗を返し、元fieldの所有やcloneを勝手に作らない。単独progressionはfieldsの借用＋limitsで同じ共通実装を利用できる。

- fieldAtはgeometry範囲内posの最初の包含欄。複数重複を先頭一致とする原版順を保つ
- next/prevは位置のstable順、strict >/<、wrap。Tabとは別API
- standard fieldsはcontinuedなし/firstのみでindex stable順。progressionStuckは0<n<=全field数かつn>standard数。番号の0/範囲外はtargetNone
- Tabは現在入力欄の進行targetが非protectedならそこ。stuckなら元pos。なければ後方のstandard入力欄、wrap時は原版どおり最初の非protected。先頭SOかつopen以外なら+1
- Backtabはpos-1、手前SOならもう1減、欄頭のとき逆progressionを原版順で探す。なければ<=qの最後のstandard入力欄/末尾wrap。先頭SO補正も同じ。完全DBCSsession/dispatcherは持たずD4のknown差を別分類する
- screenTextはgeometry全桁を行順に走査し、missing/empty charはspace、他は元UTF16全unitを結合。全角tailの空はspace。長さがcells数と等しいと仮定しない
- findAllTextは空queryならempty、UTF16 unitで重なり一致を返しindex+1。線形走査（KMP等）とwork予算で巨大なquery積の無制限比較を避ける。textをUSVやcodepoint indexへ変換しない
- fieldAfterLabelは一致の開始row/colでnarrowを適用し、同じ行のcol>=rc.col+label unit長の最寄りinput、coordinate IDで重複除去。fieldInRowWithは開始row集合と任意colだけ。0一致None、複数はAmbiguous。candidate nearは元screenTextの該当行相当UTF16 sliceをJS trimし先頭60unit。field/nearの出力総量とworkを先に検査する

### 欄の検証
可変bufferに依存せず`FieldValidationSpec{ffw:u16,dbcs_type:Option<DbcsFieldType>}`と任意Positionを受ける。`validate_field_content(value:&[u16],spec,&Codec,current:&[u16],at:Option<Position>,limits)->Result<(),ScreenError>`。field名や値は例外文へ入れず、原版の位置/CCSIDを示すFieldType文言を保つ。

pipelineはF6の順で共通化する。入力value/currentの総unitを確保前に検査。codepoint単位でraw/tail/NULを除きsplit前半を復元。current由来のcodepointをshift検査だけ免除し、DBCS/codec検査ではtyped全体を使う。numeric/digitsだけcheckedのJS trim、alphaはtrim無し。shiftの文字分類はF8の実ACS BMP rangeを共通predicateとして採る。補助面letter/digitをRustの新Unicode表で勝手に受理せず、actualJava char分類の単位/データで明示する。Unicode入力の旧ASCII拒否はintentional correctionに分ける。

DBCS-onlyはonly/pure。codec.encode_dbcs_charで全typed文字が表現可能か検査し、open/either/SBCSはこの限定無し。最後に全typedのCodec.encodeにおけるsubstituted>0を拒否する。substitutionの有無だけが必要なので巨大なencoded全体を作らず、codepointごと（孤立unitを含む1〜2unitの借用slice）に既存Codec.encodeを呼び、substitutedだけを集計する。既存codec.rs:253〜315のSBCSはunit、Pure/Mixedはcodepointごとの置換という事実から、分割によってsubstitution有無は変わらない。1pointの一時結果は最大4byte（MixedのSO+2byte+SI）で固定、byte列を呼出間に蓄積せず、走査はwork予算へ課金する。max_output_unitsは生成UTF16だけを数え、codec byteへ換算しない。current免除がこの二つを回避しない。ffwのIO/長さ/mandatory/キー操作はこのAPIの責務外。

`self_check_digit_ok(value,kind,limits)`はJS trim後UTF16 kernel、2unit未満/all-zero特例、下位nibble>9は0、mod10/11。F14の準備後actualACS1400目標と比較する。rawfield末尾やsigned位置調整は後続callerの責務で混同しない。`is_dbcs_only`と`acs_shift_char_allowed(kind,u16)`も同じ実体を公開する。

### 列区切りと検証入口
`column_separator_runs(&[Vec<Cell>],limits)->Result<Vec<ColumnSeparatorRun>>`は保持rows/cells/text総量を検査し、行ごとのCS連続runを1起点で返す。DBCS/kind/hiddenを自分で除外せず、row末尾を閉じる。生成run個数/workも制限する。style3enumはmodelへ置き描画は後続。

新screen_probeは検証専用bounded JSON stdin/out（dev依存serde_json）としてtyped model/helperを使う。input1MiB/ops65536/output8MiB、raw unit配列、closed schema、範囲外/unknown/type/operation超過を全体拒否（exit1/empty stdout/fixed stderr）。limitsは既定以下だけ。型のerrorは正常結果へ分類し、全job成功後だけstdout。Nodeなしcompiledと黒箱負例を確認する。製品REST/MCPへ新APIを追加しない。

## 契約の保存と検証
T1で原版pure全入口を合成入力で採取し、source/dist/型のSHA/runtime/sourcecommitを保存。再採取は原版外の未作成先・環境限定・Node明示CLI、2回とroot独立比較で全byteを照合。UTF16/undefined/number/エラーをタグ化し、serializer失敗を原版例外と混同しない。通常typed/intentional correction/JS-onlyのscope、実行operationを明示。元のfixtureを後から変えずscope overrideが必要なら別manifestを足す。

独立目標は全byte属性/全sentinelと境界/補助面/UDC、ACS文字class全65536×3、準備後modulus1400、通常FFT13440位置/SO7676位置とknown境界差、列区切りの全短boolean組/DBCS/行末、各limit exact±1/zero/overflow、入力privacy/曖昧/拒否時非変更/Debug秘匿。model20宣言117memberは全member値を持つ合成例と欠落/false/空の型往復・対応表で検査する。ACSを起動する通常testを作らない。実機資産/値を変更する入力試験は行わず、host/完全キー動作の未確認は残す。

## ドメイン固有の考慮
原典直読はroot、他contextには内部整合と実装を委譲する。独占source/commentを写さず測定した数値事実だけを使う。非表示/DBCS/空き/外字/sentinelを1つの文字種へ潰さない。ACSのhidden色情報損失例外は複数実観測の根拠を残す。純粋snapshot検索は元の座標/文字indexの違いを隠さず、実端末のOSキー操作と別の完了判定にする。

## エラー処理 / 異常系
全入力検査を確保前に行い、limit/geometry/overflow/privacyは値を含まないtyped error。pure処理なので失敗でinputは変更しない。任意の探索結果を先頭へ勝手に縮めずAmbiguousにする。予算失敗で途中matches/runs/部分JSONを返さない。未知enumやRust型外numberはsilent castしない。大量のsort/比較がwork予算外で増えないよう候補数に比例する事前計算または逐次課金を共通化する。

## 受け入れ基準との対応
- AC1: F1/型inventory/全member合成例から対応表とraw model/Debug/ScreenView privacyを検証
- AC2: F2/F3/F9の全byte/コード点/列run合成入力とactualACS32属性・情報保持例外を比較
- AC3: F4/F5/F12の原版合成snapshot/位置/label/narrowとACS通常/SO各位置を入力とし、typed検索/移動とknown差を確認
- AC4: F6〜F8/F14のvalue/current/Codec/FFWとactualBMP/準備modulus、各budget/不正/秘密入力を用いる
- AC5: F10/F11・T1保存契約から再採取指紋/分類/compiled Nodeなし/依存方向を確認
- AC6: A8の両OSworkspace/examples/compiled/nativeの実成果物を回帰し、親T10に範囲/未完了を同期
