# タスク: native画面のモデル・参照・静的文字規則

## 実装方針
design/architectureに従い小さいseamから直列で実装する。旧契約採取やJSON観測APIを作らず、native直接期待とACS数値目標を使用。各taskの必要検証・独立点検・strict/local commit成功を確認して次へ進む。

## 作業順序と依存関係
下の依存に従う。geometry/attributes/fieldを確定してowned modelと秘匿walkerを作り、そのconsumerとして参照/検索を追加する。異なる公開経路に秘匿判定を再実装しない。

## 分割判定
単一work・subtask無し。共通model/walker/費用/入力metadataを同じ契約で共同検証する規模で、さらに家族階層を作る利益が無い。段階commitで独立点検可能な6seamとし、完全DS/Session/新UIは別workへ残す（D1–D4）。

## リスク / 留意点
Twoの片側hidden、重なり欄、DBCS/Unicode複合、非表示色情報、定義順/progress、位置0/最終桁、queryとphys span、コードページ/文字種と実typingの混同が重点。原典/実機/外部照合はroot専管、未確認のdispatcherやhost形式を正常値へ埋めない。秘密envを読まない。

## テスト方針
各taskはmodule/native test、fmt/clippy、両OS scoped checksを必要範囲で実施。T6でworkspace/examples全体build/test、compiled全test Nodeなし、既存launcher/SCS native/helper、cross独立点検とACの記録。privacy/preflight/range等の重要guardは変異で検出力を確認する。新UI無しのためIME/実印刷等は合格へ含めない。

## タスク
- [x] T1: screen専用error/limits/checked geometryと32属性を追加する
      対象: 新規 `crates/tn5250/src/screen/{mod,error,limits,geometry,attributes}.rs`, `src/lib.rs`, `tests/screen_primitives.rs` / 根拠: research A1/A2/F3/F4, architecture基礎module
      依存: なし
      AC: AC1, AC2, AC5
- [x] T2: native欄metadata/FFWと構造検査を追加する
      対象: 新規 `screen/field.rs`, `screen/mod.rs`, `tests/screen_fields.rs`, `tests/screen_field_acs.rs`, `tests/data/screen-field-*`（root追加ACS数値、D5） / 根拠: research F2/F6/F10/F12, design属性と欄
      依存: T1
      AC: AC1, AC2, AC4, AC5
- [x] T3: typed cell/owned Screen・span秘匿closureと公開snapshot walkerを追加する
      対象: 新規 `screen/model.rs`, `screen/mod.rs`, `tests/screen_model.rs`, model整合に必要なfield/limits / 根拠: research F1–F4, design D2/D4, architecture PublicWalker
      依存: T2
      AC: AC1, AC2, AC5
- [x] T4: 欄位置/FFT参照・text/row_text・CS境界とphysical span検索を追加する
      対象: 新規 `screen/{reference,search}.rs`, `screen/mod.rs`, modelのconsumer用内部borrow, `screen/field.rs`のProgressionと既存field/model試験（D7のpaired修正）, `tests/screen_reference.rs`, `tests/data/screen-navigation.json` / 根拠: research F3/F5–F8、design参照/検索
      依存: T3
      AC: AC2, AC3, AC5
- [x] T5: ACS文字分類の数値表と静的文字規則/host byte検算を追加する
      対象: 新規 `screen/{character_class,validation}.rs`, `screen/mod.rs`, `tests/screen_validation.rs`, `tests/data/screen-validation.json`, `tests/data/screen-checksum.json`（root実byte観測F14） / 根拠: research F9–F12, acs-numeric-observations, design静的入力規則
      依存: T4
      AC: AC2, AC4, AC5
- [ ] T6: 両OS全体・compiled Nodeなし・native回帰を検証し公開手順と親の残りを同期する
      対象: workspace全体/tests、既存 `scripts/native-smoke.py`/SCS/Windows wrappersの実行、新規`docs/reference/native-screen-model.md`, README/AGENTS、親T10計画、work検証/引継ぎ記録 / 根拠: research A5, architecture tasks申し送り
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6
