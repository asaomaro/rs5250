# タスク: native表示datastreamと有界な画面適用

## 実装方針
design/architectureのprivate frame・共有ledger・immutable projectionを順に組み立てる。旧Node型/保存/JSON観測APIや初回変換を作らない。原典/実機/外部照合はrootが担当し、実装者はroot numericと内部Rustアンカーを使う。各taskの必要検証/独立点検/strict/local commit成功後に次へ。

## 作業順序と依存関係
下の依存に従う。まずACSの4桁と保持欄に合わない既存model制約を直し、private frameを作って標準WTD、control/協調的message待ち、DBCS/Unicode、保存へ進む。単独task段階で未実装入口やno-op成功を公開せず、その時点で動く境界だけを追加する。

## 分割判定
単一work、subtask無し。frame/projection/適用/control/continuation/saveが同じ所有とledgerを共有し、最終的な共同検証を要する。低結合な別サービス群ではなく、一つの表示適用stateのseamを8段階commit/独立点検する。family層を追加して同じownerを複数子へ配る利益が無いため、直列taskで刻む。

## リスク / 留意点
4桁Trail/hidden/search、creationとretainedの区別、既存SF reuse/旧長、CCSID/BMP幅/NLS/Unicodeの単位、WCC1 MDT有無、WCC2とEOR、messageの正常suspendとatomic error、counter/tape共有、保存control subset/SBA/別READが重点。未対応CFW/extensionは具体的に残し、host表示の前にlocal既定bufferを成功としない。秘密envとvendor表現を読取/追跡へ漏らさない。

## テスト方針
各taskは意味のあるnative直接試験、numeric切出し、fmt/clippy、両OS scoped確認と重要guardの変異を行う。全体でLinux/Windows workspace/examples/test、compiled全本Nodeなし、必要native GUI回帰を行う。liveはRAM内の同一GDSをACS/nativeへ適用して安全metadata/digestを比較し、実画面を保存しない。SBCS任意FontMetricsのGUI配置、完全READ送信、実保存echo/完全Session/新UI/IME等は未検証を明記する。

## タスク
- [x] T1: One/Two/Four spanと全consumerの秘匿・物理参照を揃える
      対象: `crates/tn5250/src/screen/model.rs::Columns/Screen::new/PublicWalker`, `reference.rs::text_range`, `search.rs::search_pass`, `validation.rs::check_character_rules`, `tests/screen_model.rs`, `screen_reference.rs`, `screen_validation.rs`、必要なfield/paired呼出側 / 根拠: research F12/F13/F20、design span、D3
      依存: なし
      AC: AC1, AC2, AC4
- [x] T2: 新規欄の作成検査と保持shape・未解決progressの参照を分ける
      対象: `screen/field.rs::FieldSpec::validate`, `model.rs::Screen::new`, `reference.rs::next_input_start`, `tests/screen_fields.rs`, `screen_field_acs.rs`, `screen_model.rs`, `screen_reference.rs`と数値field/update目標 / 根拠: research F14、internal F6、D4
      依存: T1
      AC: AC1, AC2, AC4
- [x] T3: datastream専用error/limits・private frameと有界projectionを作る
      対象: 新規 `crates/tn5250/src/datastream/{mod,error,limits,frame,projection}.rs`, `lib.rs`, `screen/model.rs` crate内shared Budget core、native frame/ledger/projection試験 / 根拠: internal F1/F3/F5/F7/F8、architecture各owner、design費用/所有
      依存: T2
      AC: AC1, AC2, AC4
- [x] T4: 標準WTD/byte/order/SFと属性・位置の適用を実装する
      対象: 新規 `datastream/{commands,write,field,apply}.rs`, `protocol/gds.rs`の共有noalloc core（D14）、frame/projection、native WTD/field試験と `tests/data/display-*` 数値切出し / 根拠: research F1/F2/F5/F14/F18、internal F3/F4、design対応表
      依存: T3
      AC: AC1, AC2, AC4
- [x] T5: GDS/control・WCC/clear/roll/read・message ack/continuationを実装する
      対象: `datastream/apply.rs`, `frame.rs`, `limits.rs`, `commands.rs`, `screen/limits.rs`の投影個数区切り（D17）・Reader固定診断（D18）、必要なら `datastream/control.rs`、native control/message/rollback/ledger試験、numeric WCC/MDT/message/size切出し / 根拠: research F4/F6/F15–F18、design D7/D8、architecture sequence
      依存: T4
      AC: AC1, AC2, AC3, AC4
- [x] T6: DBCS/NLSとUnicode WDSF・canonical幅を実装する
      対象: 新規 `datastream/{text,unicode_width}.rs`, write/field/frame/projection/control、screen field/reference/validationと全paired consumer、native text/span/UTF16/partial overwrite/短WEC試験、numeric text/width切出し / 根拠: research F11–F13/F20、internal F7、D3/D9
      依存: T5
      AC: AC1, AC2, AC4
- [x] T7: native自身のbounded保存/復元と型付きresponse effectsを完成する
      対象: 新規 `datastream/saved.rs`, apply/frame/control/limitsのinactive・dirty owner、query effectsと既存GDS builder呼出、native save/read/query/effects試験とnumeric save/control切出し / 根拠: research F9/F10/F19、internal F3、design保存subset/D6
      依存: T6
      AC: AC1, AC2, AC3, AC4
- [ ] T8: 両OS全体・compiled/native・live RAM比較と公開/親引継ぎを確定する
      対象: workspace/tests、新規bounded `crates/tn5250/examples/display_probe.rs` 等の検証入口、既存native/Windows wrappers実行、新規 `docs/reference/native-display-datastream.md`, native-screen-model/README/AGENTS、親T10計画、work検証/後続記録 / 根拠: research F7/F8、architecture申し送り、design AC対応
      依存: T7
      AC: AC1, AC2, AC3, AC4, AC5, AC6
