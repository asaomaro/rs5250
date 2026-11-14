# 調査: baseの純粋処理と文字列表現

## 調査の問い
- Q1: 対象関数の現行契約と原典はどこか
- Q2: Rustの文字列・位置・型で失う情報はあるか
- Q3: Nodeを通常の開発依存に戻さず互換性を検証できるか

## 判明した事実
- F1: 移行元 `packages/base/package.json` は実行時依存を持たず、Apache-2.0を宣言する。対象外のlogger、device-env、socket診断等も含まれるため、今回のsliceを全base完了とはできない
- F2: `packages/base/src/errors.ts::ErrorCode` は27コードの閉じたunion。`As400Error` はcode/messageと任意のcauseを保持する。CONNECT_FAILEDとCONFIG_ERROR、FORBIDDENとACCESS_DENIED等の用途が分かれている。主エージェントがunionとconstructorを開いて確認した
- F3: `identifier.ts::{isValidIdentifier,assertIdentifier}` はtrim→toUpperCase→ASCIIの許容集合1〜10文字を検証する。数字始まりも許可し、不正時はCONFIG_ERRORと元値を含む案内。Rustのtrimへ単純置換しない
- F4: 原版の実行でBOM付き識別子は受理、NEL付きは拒否、`ßﬃ` は `SSFFI` になることを確認した。根拠: F3のcompiled実装へ合成文字だけを渡した実行。ECMAScript空白とRustのUnicode空白を区別する必要がある
- F5: `csv-parse.ts::parseCsv` は最初のBOMを1つ除き、空の物理行を捨てるが引用付き空欄は残す。列数の不一致は許す。引用の閉じ忘れ／途中の引用／閉じ引用符の後の文字はCONFIG_ERROR。物理行は引用外のCR/LF/CRLFで進み、引用内ではLFだけを加算する（本文の分岐を直読）。この差を推測で修正しない
- F6: `split-statements.ts::splitSqlStatements` は引用・コメントとBEGIN/CASE/IF/WHILE/REPEAT/LOOP、FORの前後語を扱う。ENDの末尾語を読み飛ばし、深さを負にしない。原文の開始位置はJSのUTF-16 code unit位置である。`SELECT '😀'; SELECT 2` のoffsetは原版実行で `[0,13]`
- F7: `summarizeSql` は先頭コメントを飛ばし、本文が無いと元入力へ戻し、空白を潰す。長さ判定とsliceはUTF-16単位で、0や負の整数でもsliceの相対末尾規則が働く。原版の `summarizeSql('😀X',2)` は `[55357,8230]` というcode unit列を返す。これは孤立した上位surrogateを含む
- F8: Rust 1.100.0の小さな実行で `String::from_utf16(&[0xd83d])` が失敗することを確認した。F7の結果を通常のStringへ強制変換すると情報を失う。期待値はUTF-16 unit配列として言語非依存JSONへ記録できる
- F9: `east-asian-width.ts::{isFullWidth,isCertainWideGlyph}` は各々の独立した範囲表と最初のcode pointだけを使う。U+A000の原版実行はfull=false/certain=trueで、包含関係を仮定できない。半角カナ、U+FFFD、空文字、補助文字もそのまま表の範囲で判定する
- F10: `packages/base/test/csv-parse.test.ts` の定義は16件、`split-statements.test.ts` は24件（内部索引調査でカウント）。主エージェントも全文を開き、引用・空行・複合文・CURSOR/HANDLER FOR・FOR EACH ROW・開始位置の観点を確認した
- F11: 要約は現在web-uiのSqlPaneとPlanViewerがbaseから直接利用する（`components/SqlPane.vue` / `PlanViewer.vue`）。今回のRust API追加はそのVueコードを変更しない

## 影響範囲
- 新しい `crates/base` とCargo workspace、`contracts/base/` のfixture
- 原版の参照採取用generatorは `reference/base-oracle/` へ隔離し、通常build/testでは呼ばない
- 親work T8-1/T9-1へ結果を同期し、T8/T9全体は未完了のまま保持する

## 実現性 / リスク
- 純粋な処理なので新たなホスト接続やOS UIの実機操作は不要。原版のcompiled関数を合成値で参照し、出所とhashを記録できる
- 切詰め結果はUTF-16単位の表現が必要。SQL開始位置をUTF-8 byte位置へ変えない
- 通常のRust入力文字列は整形式Unicode、要約長は整数という範囲を公開する。JSの任意の動的型／非整形式入力全体をRustのstring APIが受理すると主張しない

## 実装アンカー
- A1: `../ts5250/packages/base/src/errors.ts::ErrorCode/As400Error` — code集合と原因の語彙
- A2: `../ts5250/packages/base/src/identifier.ts::assertIdentifier` — 正規化と案内
- A3: `../ts5250/packages/base/src/csv-parse.ts::parseCsv` — CSV状態機械とエラー
- A4: `../ts5250/packages/base/src/split-statements.ts` — split/summaryと字句helper
- A5: `../ts5250/packages/base/src/east-asian-width.ts` — 2つの範囲表
- A6: `Cargo.toml` と新規 `crates/base` — 既存workspaceへGUI非依存libraryを追加する位置

## 実装時の注意
- 元版のコードは当PJの原典である。コメントはRust側の意図として書き起こし、実在する関数名・work名で参照する
- BOMを空白として扱う場面とCSV先頭で1つだけ落とす場面を混同しない。NELをRust標準trimに任せない
- CSVの物理行番号、SQLのoffset、要約長の単位を別々に確認する
- 正常値だけの自己参照試験を作らず、原版から採った期待値と異常・境界の形を検証する。通常試験でgeneratorを起動しない

## designへの申し送り
- libraryの実行時依存ゼロを維持する。公開語彙・識別子、CSV、SQL、幅を別タスクに分けてコミットする
- JSON fixtureには整形式の入力と、SQL要約の期待UTF-16 unit列を記録する。Rust側もその列を失わないAPIを持つ案を採る
- エラーのsourceはRustの標準error型で保持し、TSの任意objectのcauseがそのままFFI互換になるとは主張しない
