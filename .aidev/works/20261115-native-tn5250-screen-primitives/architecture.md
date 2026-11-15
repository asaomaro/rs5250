# 構造設計: 画面modelと検査済み借用参照

## 方針と出所
承認済みdesignのraw model＋ScreenView（D2）、秘匿/文字分類（D3）、pure参照と完全キー操作の区別（D4）、point codec検査（D5）を構造へ分ける。原版/ACSの事実はresearch F1〜F15と保存数値を参照し、この文書では追加照合・新しい互換判断をしない。

```mermaid
flowchart TD
  Caller[後続buffer / Session等] --> View[ScreenView::new]
  Probe[screen_probe / 合成試験] --> View
  Probe --> Pure[属性 / sentinel / 欄検証 / 列run]
  View --> ModelCheck[借用model検査]
  Search[検索 / 位置 / 移動] --> View
  ModelCheck --> Types[screen::types]
  ModelCheck --> Budget[ScreenLimits / private budget]
  Search --> Budget
  Pure --> Types
  Pure --> Budget
  Pure --> Text[既存Utf16 / code_points + JS trim]
  Pure --> Codec[ebcdic Codec / 小さなpoint検査]
  Budget --> Errors[ScreenError / base所有error]
  Search --> Text
```

通常依存は既存base/ebcdic/ryu-jsだけ。wireの型/予算/fixtureを変更せず、screenから他crate型を再輸出しない。SCS・hostserver・server・desktopへの依存を足さない。JSON/Node/ACS/GUI/I/Oは製品screen領域へ入れない。

## 所有とモジュール
| 所有元 | 責務 / 境界 |
|---|---|
| `screen/types.rs` | 全20宣言/117memberを対応表どおり保持するowned model、関連enum/Position/Rect/GUI型。文字は既存Utf16、optionalはOption、Clone可、内容を伏せたDebug |
| `screen/limits.rs` | ScreenLimits/ScreenResourceとprivate checked budget。cell/row/field/GUI/text/query/output/match/workを別単位で計数。wireのResourceを流用しない |
| `screen/error.rs` | ScreenError、MatchKind/MatchCandidate。Baseはbase所有As400Error、診断はquery/value/nearを伏せる。候補構造値の明示参照は可能 |
| `screen/search.rs` | ScreenView、共通のborrow model検査、位置/欄/進行/Tab/文字列/ラベル検索。snapshotを変更せず、戻り欄はborrow |
| `screen/attributes.rs` | 全byte→Copy AttrProps、表外は20の既定値。hidden色保持はD3の例外として表と根拠を分離 |
| `screen/sentinel.rs` | raw/attr/split/keepの固定長生成・先頭codepoint判定/復元、予算付きstrip。一般外字をkeepとして無条件解釈しない |
| `screen/validation.rs` | FieldValidationSpec、FFW段階、ACS BMP分類predicate/数値range data、self-check。可変Field/ScreenBuffer/打鍵処理を持たない |
| `screen/column_separator.rs` | 借用rowsからCS run抽出。共通cell走査/計数を使うが、画面geometryや描画styleによってrunを変更しない |
| `screen/mod.rs` / `lib.rs` | `pub mod screen`とown APIだけを明示公開。既存terminal_type::ScreenSizeと別の一般geometryを扱う |
| `text.rs`（必要な追加だけ） | 既存code_pointsを共用。raw UTF16のJS trimはbase::whitespaceを参照し、Java trim/ASCII末尾spaceとは別入口 |
| `examples/screen_probe.rs` | 検証専用closed JSON→同じtyped API。独自のmodel秘匿・検索・FFW実装を作らない |

対応表は7alias＋13interface、全117memberを個別行にする。内訳はCell11/Field26/GuiChoice6/SelectionField7/WindowTitle4/Window10/BorderChars8/Border2/Grid11/Scroll7/Constructs4/WriteExtent4/Snapshot17（research F1のinventory）。Cell.dead/keepはoptional literal trueなので`Option<()>`のpresence markerでNone/trueだけを保持し、falseはJS型外。一般のoptional booleanは`Option<bool>`でSome(false)も保持する。

private model walker/予算補助を必要ならscreen内で分離する。検査コードのコピーや、未使用の公開stubを先に作らない。型対応表とsource/intentional/JS-only分類はcontracts側で保持し、runtimeへ観測器を依存させない。

## 公開境界と寿命
```rust
ScreenView::new(snapshot: &ScreenSnapshot, limits: ScreenLimits)
    -> Result<ScreenView<'_>, ScreenError>;
screen_length(rows: usize, cols: usize, limits: &ScreenLimits)
    -> Result<usize, ScreenError>;
pos_to_row_col(pos: usize, rows: usize, cols: usize, limits: &ScreenLimits)
    -> Result<Option<Position>, ScreenError>;
row_col_to_pos(at: Position, rows: usize, cols: usize, limits: &ScreenLimits)
    -> Result<Option<usize>, ScreenError>;
field_id(field: &Field, limits: &ScreenLimits) -> Result<Utf16, ScreenError>;
field_start(field: &Field, rows: usize, cols: usize, limits: &ScreenLimits)
    -> Result<Option<usize>, ScreenError>;
is_input_field(field: &Field) -> bool;
```

geometry不正/overflow/予算はErr、正しいgeometry内での位置0/範囲外はNoneに統一する。field metadataの位置不正は各helperのskip/Noneを維持する。FieldIDはASCIIでも生成unit数を確保前に検査し、max_output_units=0を特別に通さない。is_input_fieldは!protectedだけの固定判定である。

ScreenView<'a>は`&'a ScreenSnapshot`とlimitsだけを保持する。query/ID/labelは`&[u16]`を借用する。各helperのcall-local budgetはview構築時の検査budgetとは別で、保持済みmodelを再cloneして検査しない。

```rust
impl<'a> ScreenView<'a> {
    pub fn field_at(&self, pos: usize) -> Result<Option<&'a Field>, ScreenError>;
    pub fn field_by_id(&self, id: &[u16]) -> Result<Option<&'a Field>, ScreenError>;
    pub fn next_input_field(&self, pos: usize) -> Result<Option<&'a Field>, ScreenError>;
    pub fn prev_input_field(&self, pos: usize) -> Result<Option<&'a Field>, ScreenError>;
    pub fn tab_position(&self, pos: usize) -> Result<Option<usize>, ScreenError>;
    pub fn backtab_position(&self, pos: usize) -> Result<Option<usize>, ScreenError>;
    pub fn progression_target(&self, n: usize) -> Result<Option<&'a Field>, ScreenError>;
    pub fn progression_number_of(&self, field: &Field) -> Result<Option<usize>, ScreenError>;
    pub fn progression_stuck(&self, n: usize) -> Result<bool, ScreenError>;
    pub fn screen_text(&self) -> Result<Utf16, ScreenError>;
    pub fn find_all_text(&self, query: &[u16]) -> Result<Vec<usize>, ScreenError>;
    pub fn field_after_label(&self, label: &[u16], narrow: &NarrowOptions)
        -> Result<Option<&'a Field>, ScreenError>;
    pub fn field_in_row_with(&self, text: &[u16], col: Option<usize>)
        -> Result<Option<&'a Field>, ScreenError>;
}
```


rootのarchitecture選択として、検索条件は`NarrowOptions { rows: Option<(usize,usize)>, cols: Option<(usize,usize)> }`。両端inclusive、逆順は一致無し、0も絞込境界として受理する。`field_after_label(label: &[u16], narrow: &NarrowOptions)`、`field_in_row_with(text: &[u16], col: Option<usize>)`はviewメソッドで上記borrow欄またはAmbiguousを返す。位置と文字列のUTF16一致offsetは別の単位として扱う。

```rust
progression_number_of(fields: &[Field], field: &Field, limits: &ScreenLimits)
    -> Result<Option<usize>, ScreenError>;
progression_target<'a>(fields: &'a [Field], n: usize, limits: &ScreenLimits)
    -> Result<Option<&'a Field>, ScreenError>;
progression_stuck(fields: &[Field], n: usize, limits: &ScreenLimits)
    -> Result<bool, ScreenError>;
validate_field_content(value: &[u16], spec: FieldValidationSpec, codec: &Codec,
    current: &[u16], at: Option<Position>, limits: &ScreenLimits)
    -> Result<(), ScreenError>;
self_check_digit_ok(value: &[u16], kind: SelfCheckKind, limits: &ScreenLimits)
    -> Result<bool, ScreenError>;
column_separator_runs(rows: &[Vec<Cell>], limits: &ScreenLimits)
    -> Result<Vec<ColumnSeparatorRun>, ScreenError>;
```

上のprogression単独関数とviewは同じ実体を使う。root選択によりnumber_ofはstandard内のindex一致の最初を1起点で返し、無ければNone。n=0はtarget None/stuck false。戻り欄の寿命はfieldsの借用に結ぶ。Tab/Backtabのpos-1/手前SO補正はchecked/saturating subtractionで負側の未一致/wrapを表し、usize wrapを作らない。

属性の`decode_attribute(u8)->AttrProps`とsentinelの固定長生成/Option復元はviewを要求しない。`split_lead(&[u16])->Option<Utf16>`、`strip_sentinels(input:&[u16],limits:&ScreenLimits)->Result<Utf16,ScreenError>`は元unitを保持する。`is_dbcs_only`と`acs_shift_char_allowed`はvalidation内の共通predicateを公開し、probe/別consumerへ判定表を複製しない。

## 検査と処理の流れ
1. view構築は全stored rows/cells/fields/GUI/textを借用走査し、総量/work・正geometry・checked積を検査する。geometry外の余りも検査費用と秘匿検査の対象。欠けたrow/cellは補充copyを作らず許容する
2. 公開snapshot境界ではhidden Field.valueはempty、nonDisplay Cell.textはemptyまたはASCII space単unitだけ、rawByteは無しとする。Unicode空白全般を許さない。producerのmask処理をviewで再構築せず、不正ならInvalidModel。GUI/metadata/keep/deadは対応表どおり保持する
3. view参照はgeometry外を検索せず、元順序/重複を保持する。位置順/index順のstable処理はboundedなindexだけを補助保持し、比較/整列費用もworkへ先行課金または逐次課金する
4. screen_textはgeometry順、missing/emptyをspace、他は全UTF16を計数後に生成する。KMP等の補助配列は検査済query長で制限し、一致結果はmax_matches、生成textはmax_output_unitsを検査後だけ確保する。重なり一致のindex+1を保つ
5. ラベル検索は候補IDで重複除去し0/1/複数を区別。候補nearは該当行相当sliceをJS trim→先頭60unitとして、ID/nearの出力総量を先に検査する。失敗で途中候補を成功へ縮めない
6. 検証はvalue/current総unit→sentinel/NUL除去・split復元→currentによるshift限定免除→指定分類/trim→DBCS-only→codecの順。同じtyped列をDBCS/codecへ通し、current免除を流用しない
7. D5のcodec検査は正規化後typed文字列のpointを1〜2unitずつ借用してCodec.encodeしsubstitutedだけ検査する。最大4byteの一時結果を直ちに捨て、encoded全体を蓄積しない。byteをmax_output_unitsへ混ぜず、point走査はworkへ課金する
8. self-checkはJS trim後のUTF16 kernel。column runは独立のrows/cells/text/work検査を共通walkerで行い、row末尾を閉じる。hidden/DBCS/kindを理由にCSを除外しない

ScreenResourceの全既定値はdesignの表を唯一の正典とする。入力検査・出力計数・query照合・比較/整列・候補/run追加をworkから無料にしない。各callは予算失敗時Errだけを返し、元modelを変更せず、部分matches/runs/生成textを成功として返さない。

## 検証入口・保存値・タスク分割への接点
screen_probeはinput1MiB+1検出/総operation65536/output8MiBを独立に制限する。unknown key/type/範囲/operationとJSON予算違反は固定stderr/exit1/empty stdout、typed ScreenErrorは内容を伏せた正常結果。raw unit配列と省略/空/falseを保持し、limitsは既定以下。全traceを巨大Value化せず、serialization前にも残量を検査して全job成功後だけstdoutへ出す。

T1保存値→model/limits/error/view構築→属性/sentinel→参照検索/移動→分類/検証/self-check→列run→probe/Nodeなし経路→文書/親同期→両OS最終回帰へ分割できる。model/予算walkerをconsumerより先に確定し、prototype/未知number/参照同一性等をtyped実装へ混ぜない。対応表の全member/optional、全byte/sentinel/ACS分類/準備modulus、検索/移動のknown差、各予算とprivacy/Debugは該当ownerの契約試験へ結ぶ。

原典確認と新しい実測はroot担当。通常testsは保存値とRustだけ、probeは同じlibrary APIを使う。既存wire/API/全compiled成果物と両OS既存nativeを回帰し、新GUI/実ホスト入力/完全Session/IME/印刷/macOSを合格へ読み替えない。
