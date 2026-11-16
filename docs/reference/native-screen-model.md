# Native画面モデルと純粋な参照・入力検査

`ts5250_tn5250::screen`は、物理桁とUnicode意味文字、privateなhost byteを分けるRustの画面基盤です。旧Node API・保存形式・sentinelの互換入口はありません。表示命令適用は[datastream層](native-display-datastream.md)が所有します。標準欄の論理鍵盤dispatcher・editing・完全READは[入力層](native-display-input.md)が所有します。Session、transport、新UIへの結線は後続です。

## 所有APIと単位

型は`screen::{geometry,attributes,field,model,limits,error,validation,character_class,search}`の所有moduleから参照します。他crateの型を中継しません。

| API・型 | 現在の契約 |
|---|---|
| `Geometry::new(rows, cols, &limits)` | 正の寸法・checked積。位置・row・colは0起点の物理桁。`position`/`row_col`は範囲外を拒否し、`forward`/`backward`だけが一桁wrapする |
| `DisplayAttribute::new(byte)` | 20..3Fだけを受理。7色、reverse/underline/blink/CS/nonDisplay。既定20、未知値fallback無し |
| `FieldSpec` / `Ffw` | 定義順の開始位置・表示長・raw FFWと各flag、DBCS/continued/progression/Unicode/検算metadata。本文を重複保持しない |
| `Screen::new(geometry, cells, fields, navigation, &limits)` | 型付きcellと欄を借用preflightしてから所有。geometryと個数、One/Two/FourとTrail、control集合、保持欄の範囲・表現shapeを検査 |
| `snapshot(&limits)` | raw無しの`PublicScreen`。geometry/navigation/欄metadataと秘匿済みcellsを所有 |
| `field_at(position, &limits)` / `field(id)` | 最初に範囲が合う定義index / 欄metadata。不存在はNone、位置範囲外はerror |
| `next_input_start` / `previous_input_start` | 位置とlimitsを受けるpure FFT参照。定義順・bypass・continued・進行先とSO開始を扱う。このreadonly入口だけでは完全Tab/Backtabにならない |
| `text(&limits)` / `row_text(row, &limits)` | Stringの意味文字。trimも改行挿入もしない。UTF8 byte/scalar順を物理位置と混同しない |
| `column_separators(row, &limits)` | 0..colsの境界index。隠しCSも保持。描画pixelの一致は保証しない |
| `find_text(query, &limits)` | exact scalar KMP。重なる全matchを画面順で返す。`TextMatch { start, end }`は物理startとexclusive end。行跨ぎ可、画面末尾wrap無し。空query拒否、casefold無し |

Glyphの`char`と`Columns::{One,Two,Four}`は独立です。補助文字も1scalarで、Unicode幅から物理占有を推測しません。Two/Fourの次にそれぞれ1/3桁のTrailが必要で、行跨ぎは許可、最終screen端からのpair wrapは拒否します。`RawGlyph::new`は1..4byteだけを固定小配列へ保持し、Screenから取り出すpublic raw getterはありません。

4桁spanは[表示命令調査](../../.aidev/works/20261115-native-display-datastream/research.md)F13のUnicode書込実測に基づく拡張です。EBCDICのDBCS補助文字が常に4桁という意味ではなく、producerが占有を明示します。

Progressionは`None`（未指定）、`Sequential`（明示FCW8800のtarget0）、`To(n)`（standard listの1起点番号、0不正・未定義の将来先も保持可）です。標準listはcontinued None/Firstを含み、bypassも番号を占めます。`NavigationState { cursor_progress }`は独立の状態で既定falseです。残る欄から導出しません。ACSでは進行欄追加後にFFTをclearしてもglobal状態が残る経路を観測したため、producerが明示して保持します（D7/D8）。

FieldSpecの`len`は宣言された物理display長、必須の`input_len`はproducerが確定した現在の入力範囲長です。秘匿は`len`全域を対象とし、入力欄参照と静的fit検査は`input_len`を使います。Unicode producerは現在のtranslated値から入力範囲を算出し、宣言長を上書きしません。

FieldSpecの`validate_shape`は正の長さ・plane範囲・表現整合を検査します。`validate_for_creation`は追加で新規欄のDBCS/signed/self-check長やcontinued同行を検査します。Screenは保持shapeだけを要求し、既存FFW更新後の短いsigned欄なども表せます。未定義のprogress先をforward参照した時点で、有限走査後にInvalidFieldを返します。新規作成の長さ真理表をすべての保持状態の条件にしていません（表示命令work D4/D10）。

## 秘匿と意味文字

cell属性と重なる**すべて**のhidden欄をORし、wide glyphのどこか一桁がhiddenならlead/全Trailを隠します。公開walkerはhiddenを元の型にかかわらずBlankへ置換し、snapshot/text/searchが同じ判定を使います。private rawは失わせません。datastream producerではcurrent入力表・Sysreq snapshot・Detached表に実在するnonDisplay宣言もactiveへclipしてunionします。CFで廃止された宣言を永久taintとして保持する規則ではありません。probeだけが使う全欄宣言マスクと区別します。Debugはvisibleな本文もrawも出しません。エラーも固定分類とresource/limitだけを持ちます。

可視Glyphは1scalar、Trailは意味文字を作りません。Null/SO/SI/Attribute/一般controlはspace、07はDEL、1Cは`*`、1Eは`;`です。hiddenは各物理桁がspaceになり、hidden Twoは2space、Fourは4spaceです。row跨ぎwide glyphの文字はlead側のrowへ出ます。

非表示属性27/2F/37/3Fのうち2F赤・37黄・3F青は、ACSがgreenへ減らす前のhost色情報を保持します。privacyのnonDisplayは変えません。この情報保持例外を旧フラグの復元へ一般化しません。

## 上限と失敗

| resource | 既定値・単位 |
|---|---:|
| Cells | 16384物理桁 |
| Fields | 1024欄 |
| RawBytes | 65536 byte |
| TextBytes | 65536 UTF8 byte |
| QueryBytes | 16384 UTF8 byte |
| Matches | 16384件（CS出力境界にも使用） |
| Work | 8388608論理増分 |

値0も有効です。和・積はcheckedで、overflowもtyped limit errorです。callerが渡す初期Vecの確保は保証外ですが、内部cache/索引/出力の新規確保前に費用を検査します。失敗で部分snapshot/matchを返さず、immutable Screenと外部counterは変更しません。WireLimitsは別の通信資源で、画面へ流用しません。

constructorのWorkは`3n + 2f + hidden欄の長さ合計 + 2×wide spanの桁数合計`、snapshotは`2n + f`です。nはcell数、fは欄数。constructorのrawはGlyphのraw長、構造cellは1byte、Trailは0。TextBytesは秘匿前のsemantic UTF8費用です。公開出力ではmasked値を改めて計数します。

text/row_textは対象物理範囲をcount→emitしWorkはその2倍です。rowは直接rangeを走査し、prefixを無料でskipする処理はありません。欄参照/移動は同一call-local Budgetで各走査を課金します。CSはWork `2 + 2×cols`と出力件数を検査します。

検索はqueryのUTF8 byte数を先行検査し、`query byte数 + 6m + 12n`の保守的な線形Workを補助配列確保前に予約します。mはquery scalar数。query/prefix/物理start ringをm要素で保持し、masked walkerでcount→emitします。結果件数をMatchesで検査してから出力Vecを確保します。

datastreamの投影はcrate内の同じ検査coreへ共有Budgetを渡し、count/emitとScreen構築を累積課金します。公開`Screen::new`は独立したBudgetでこのcoreを使います。datastreamの`DisplayState::new`／`screen`は、全Nullの初期24×80を私有し、所有者と呼出側のScreenLimitsの各最小値で公開画面を作ります。queryは独立した有界処理です。`apply_record`はGDS制御・WCC・標準WTD/clear/roll/READ返信を区間atomicに適用します。WEC後のWTDは`AwaitingMessageAck`として有効prefixを返し、`acknowledge_message`で同じrecordを累積予算のまま再開します。再開失敗は全stateをack前へ戻しfatal causeを返します。NLS/DBCS/Unicode overlayとboundedなnative自己保存/復元もdatastreamが所有します。field/screen READ serializer、即時返信・保留AID footerと利用者入力AIDの公開dispatcher・標準editingはdatastreamにあります。通常message継続の入力Busyと、Sysreq待機WTDだけが受ける累積入力/再開は別の契約です。入力用PS表と返信用DS表を一意owner/借用viewで区別し、retained表の非表示宣言も投影へunionします。Session/UIは後続です。SBCSの表示は汎用codec値へdisplay固有の補正を掛け、rawを保持します。先頭07のACS情報破棄は[表示work D13](../../.aidev/works/20261115-native-display-datastream/decisions.md)の限定例外です。

## 静的文字検査と検算

`validation::check_character_rules(field, relative_slot, ch, form, session_ccsid, sign_policy)`は1scalarの位置・文字種・form・encodingを検査します。`CharacterForm`はSbcs/Dbcs/Unicode{columns}、`SignPolicy`はReserved/Allowです。bypassとIOは別の拒否分類です。Only/PureのDBCS必須とUnicode formのTwo/Four必須、残り物理桁、codecの置換/符号化可否を分けます。未知CCSIDは拒否します。implicit uppercase、trim、現在文字の免除はありません。

BMP分類は観測したACS/JVMの数値rangeを固定し、Rust Unicode版へ置き換えません。alpha/numeric/digitsは2812/375/371。signed本文はdigit/NUL、末尾符号桁は既定NULだけ、Allowではspace/minus/NULです。数値分類に通ってもsession codecで表現できなければ拒否します。

Unicode欄は自身のCCSIDで1scalarを符号化します。`FieldSpec.max_return_bytes`はUnicode宣言と独立に保存する欄全体metadataであり、現validatorは総返却量も単一scalarの返却上限も検査しません。field READでのUnicode要求長/実owner境界はdatastreamが検査し、plain READはこの値を無視します（native-display-input D15）。このstatic checkerの成功は完全editorの受理結果ではありません。[入力層](native-display-input.md)が現在値・物理role・返却要求量・完了検査を同じtransactionで扱います。static入口の成功を実keypress/貼付/IMEの保証として扱わないでください。

`self_check_host(bytes, kind, &limits)`は非空host byteの下位nibbleを検算し、9超を0として扱います。RawBytes/Workに各入力長を課金します。1byteはtrue、DBCS欄で長い入力が有効なため一律33byte制限はありません。signed予約末尾を除いた範囲はcallerが渡します。Stringやtrim済み数字のAPIではありません。

## 根拠と再実行

原典・実測の条件、ACS/JVM/hash、二runの検査と訂正履歴は[research](../../.aidev/works/20261115-native-screen-model/research.md)、[measurement evidence](../../.aidev/works/20261115-native-screen-model/measurement-evidence.json)、[decisions](../../.aidev/works/20261115-native-screen-model/decisions.md)にあります。通常試験は`tests/data/screen-*`の数値だけを読み、ACS/Java/Node/元repoを起動しません。

32属性、65536 FFW、270欄長、valid BMP scalar63488×3、FFT/検索、1410host byte検算を固定しています。signed観測72件は66 scalarを実行し、孤立surrogate6件をRust char型外として区別します。当時の匿名2runは接続直後のACS buffer metadataで、GDS受信未確認のためhost表示到達の証拠にはしません（前work D11）。実受信を伴う後続の再観測は[native表示調査](../../.aidev/works/20261115-native-display-datastream/research.md)のF7/F8にあります。実ログイン/全host書式/実UIでの編集の合格ではありません。pure標準編集の後続数値検証は[native入力work](../../.aidev/works/20261115-native-display-input/research.md)へ分けています。

Linux/WindowsともRust 1.100.0の各OS用toolchainと成果物で、repo rootから実行します。wireの既存CLI試験がcompiled exampleを使うため、先にexamplesをbuildします。

```sh
cargo build -p ts5250-tn5250 --examples --offline --locked
cargo test -p ts5250-tn5250 --all-targets --offline --locked
cargo clippy -p ts5250-tn5250 --all-targets --offline --locked -- -D warnings
cargo fmt --all -- --check
```

Windowsも上のCargoコマンドをPowerShell等で実行します。Linuxバイナリを流用しません。全体とnative起動回帰は[README](../../README.md#検証)を参照してください。screen単体試験はGUI・socket・OS IME・実印刷を検証しません。現在の実装範囲と後続責務は[表示datastreamの境界](native-display-datastream.md)を参照してください。以前のscreen単体workの[引継ぎ](../../.aidev/works/20261115-native-screen-model/native-datastream-handoff.md)は当時の工程記録です。
