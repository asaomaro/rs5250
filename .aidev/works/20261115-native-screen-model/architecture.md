# 構造設計: native画面の所有・秘匿・参照

## アーキテクチャ概要
新しいscreen module内で意味と費用を閉じる。wire engine/GDSと既存のcodecを置き換えず、後続のdatastreamが同じchecked modelを作る。新UI/JSON公開の結線は含めない。

```mermaid
flowchart TB
  caller[後続datastream / native caller] --> input[Geometry / CellSpec / FieldSpec]
  input --> preflight[形・range・raw/text/work検査]
  preflight --> screen[private owned Screen]
  screen --> mask[hidden和集合 + Twoの両桁closure]
  mask --> walker[共通PublicWalker]
  walker --> snapshot[PublicScreen / raw無し]
  walker --> text[text / row_text]
  walker --> search[scalar KMP / physical span]
  screen --> refs[欄metadata / FFT参照 / CS境界]
  rules[静的character rules] --> codec[ebcdic所有のcodec/text encode]
  rules --> classes[ACS数値range / host byte検算]
```

## コンポーネント / モジュール
- error.rs: ScreenError/Resource。payload/queryを持たない固定診断。既存WireErrorを画面で肥大化させない
- limits.rs: ScreenLimitsとcall-local Budget。checked算術/累積Work、count→emitの責務。Geometry/model/search等が同じ資源分類を使う
- geometry.rs: checked rows/cols/積、0起点変換、明示wrap。wire申告ScreenSizeと別責務
- attributes.rs: raw32値/7色とflags。unknown拒否、hidden色保持例外
- field.rs: FieldSpec/DBCS/continued/progress/Unicode/self-checkとFFW照会。純粋metadataで本文を持たない。範囲/長さ/progressの最終整合はScreen constructorがgeometry/全欄を使い検査
- model.rs: RawGlyph/CellSpec、owned Screen/PublicScreen・独立NavigationStateとPublicWalker。raw/cells/fieldsの所有、preflight、秘匿closure、safe Debugを集約。内部rawのborrowはpub(crate)以下に限る
- reference.rs: Screenのtext/row_text・欄位置/FFT参照/列区切り。textはPublicWalkerを使う。CSは文字ではなくattribute/attribute-cell metadataだけを使う
- search.rs: query scalar/prefix表の事前予算とphysical span付き検索。PublicWalker以外から本文を読まない
- character_class.rs: ACSの観測済BMP range数値。出所/hash/JVM版を追える独立tableで、Java実装やコメントは写さない
- validation.rs: 位置/form/FFWとcodecの静的char検査、trim無しhost byte検算。mode切替やSessionの状態を変えない
- mod.rs: 所有moduleを公開し、他crate型や旧TS型の再輸出を置かない。関数の実装を小moduleへ分けてもpublic入口の名前を互換目的で増やさない

## インターフェース / データモデル
Geometry/DisplayAttributeは検査済みprivate値。CellSpec/FieldSpecは構築入力であり、Screenへ渡す前にcallerが保持してもScreenのprivate stateへ後から影響しない。RawGlyphは固定小配列でcloneの費用が有限、文字/byteのDebug表示を行わない。

Screenはcell/field定義順をそのまま所有する。cursor progressのglobal状態はNavigationStateとして独立に所有し、Field Progressionの存在から再計算しない（D8）。constructorのpreflightはinputを借用して行い、失敗はScreenを返さず、元の外部mutable stateやcounterも変更しない。成功後のpublic setterを作らない。field_atは最初に合う宣言を返し、重なりを住所順の並べ替えで隠さない。

秘匿cacheはcell属性と全hidden欄範囲の和集合を作り、Two lead/Trailのどちらかがhiddenなら両方へ伝播する。これは保護の派生情報であり、旧glyph二重表現ではない。構築時の費用を課金し、後からstaleになるmutation経路を持たない。PublicWalkerは固定physical cellを1回ずつ返し、hiddenならBlank、visibleならtyped PublicContentを返す。text/search用semantic walkerはこの結果だけからGlyph1scalar/Two span2/Trail省略/control可視文字を生成する。

PublicScreenはrawを持たず、hidden lead/Trailの区別もBlankへ消す。PublicScreenと関連Debugも実本文を出さず件数/分類だけにする。公開getterで見える文字と、診断に自動複写してよい情報を混同しない。

## 処理フロー / シーケンス
1. Geometry: 正値/checked積とCells上限
2. constructor: cell数一致→cell/field metadata/範囲/累積raw/text検査→field standard list/progress検査→各走査Work検査→private所有と秘匿cache確定。新規allocationに必要なcells/fields/workを確保前に検査
3. snapshot/text/row_text: call-local budgetでPublicWalkerをcount→limit確認→同じwalkerでemit。外部callback無し、同じimmutable Screenのため途中で内容が変わらない
4. search: query byte検査→scalar化/empty拒否→prefix生成Work→PublicWalkerによるsemantic tokenをKMP走査→match累積上限検査。中途結果はlocal Vecに限定し、失敗時返さない。matchはlogical indexではなくtokenのphysical span
5. char検査: geometryに対するfield位置/formの静的整合→保護/shift/符号桁→CCSID/form適合→小さな1scalarのencodeで表現可否。成功も完全typing/配置可能の保証ではない

## 設計判断
安全公開をconsumerごとに書き直さず、同じwalker/closureを使う。rawを削って秘匿する方法は後続送信の情報を失わせるため採らない。DBCS/Unicodeを幅だけから推測しない。row/colとUTF8 byte/scalar順を別にし、旧JS sentinel/offsetを基準にしない。

modelと参照・検索・validationの責務と安全境界が跨ぐため、architectureを実施した。単一workの直列taskでseamごとに緑のcommitを作れ、subtask階層の追加は不要。実際の分割はtasksで確定する。

## tasks への申し送り
順に基礎型/属性→欄→private model/公開walker→参照/検索→char/検算→両OS統合とdocsのtaskに分ける候補。各taskで直接native試験と独立点検/local commit成功後に次へ。共通moduleへ波及したら同task内でproducer/consumerを揃える。

両OS全体試験・compiled Nodeなし・既存native回帰を実施し、完全PS dispatcher/新UI/Session/実入力の未確認は親へ保持する。源泉の再測定はroot専管、通常試験は数値targetだけを読みACS/Java/Node/元repoを呼ばない。privacy closure/preflight/境界は変異で検出力を確認する。
