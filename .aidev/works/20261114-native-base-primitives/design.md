# 仕様: Rust共通語彙と純粋処理

## 概要
実行時依存ゼロの `ts5250-base` libraryを追加する。既存TSのcompiled関数から合成入力の期待値を採り、`contracts/base/fixtures.json` をRust試験で読む。原版は期待値の採取時だけ利用し、通常のcargo build/testへNodeを持ち込まない。

## 設計方針
- 原版の関数が返す観測結果を契約とし、一般的なCSV／SQL／Unicode幅crateへ置き換えて挙動を変えない
- JSの空白集合を共通helperに置く。SQLの開始位置と要約はUTF-16単位を明示し、Rustのbyte位置と混同しない
- SQL要約はUTF-16 unit列を返すAPIで保持する。孤立surrogateをStringへ暗黙変換しない。表示用のlossy変換は利用側が明示的に選択する
- 公開error型・識別子、CSV、SQL、幅を分けて検証・点検・コミットする。fixtureは先に確定する
- 既存の親architectureに従う単一base層であり、新しいI/Oや状態共有は追加しないため、今回は別architecture工程を挟まない

## 対象範囲
- `Cargo.toml` / `Cargo.lock`、新規 `crates/base/{Cargo.toml,src,tests}`
- 新規 `contracts/base/{README.md,fixtures.json}` と参照専用 `reference/base-oracle/generate.mjs`
- root README、親workのT8-1/T9-1進捗。本workの工程記録

## 依拠する既存の事実
- errors/identifierの契約はresearch F2〜F4、`../ts5250/packages/base/src/{errors,identifier}.ts` のErrorCode/As400Error/assertIdentifierを確認済み
- CSVの正常／エラーはresearch F5の `csv-parse.ts::parseCsv`、既存16テストを直読した
- SQLの字句・offset・要約はresearch F6〜F8の `split-statements.ts` と原版の実行。要約の補助文字境界はRust Stringで表現できないunit列を返す
- 幅の2表はresearch F9の `east-asian-width.ts`。包含関係は無く、最初のcode pointだけを使う
- 親workの既存層ではbaseは依存ゼロで複数protocolの下位。今回serverやdesktopがbase経由で他protocolへ依存する辺は作らない

## インターフェース / データ構造
### Rust library
- `ErrorCode`: 原版と同じ27種。`ALL`、`as_str()`、`parse(&str)->Option<ErrorCode>`。未知／大小文字違いを拒否する
- `As400Error::new(code, message)`、`with_cause(error)`、`code()` / `message()`。std::error::Errorのsourceで原因を保持し、Displayはmessageを返す
- `is_valid_identifier(&str)->bool`、`assert_identifier(&str,what:&str)->Result<String,As400Error>`。ECMAScript trim、Unicode uppercase後にASCII許容集合1〜10を検証する
- `CsvParseResult { header: Vec<String>, rows: Vec<Vec<String>> }`、`parse_csv(&str)->Result<CsvParseResult,As400Error>`
- `SqlStatement { sql: String, offset: usize }`、`split_sql_statements(&str)->Vec<SqlStatement>`。offsetはUTF-16 unit位置
- `summarize_sql(&str)->Vec<u16>`（既定30）、`summarize_sql_with_limit(&str,i64)->Vec<u16>`。負値と0を含むslice末尾規則を、広い整数型でoverflowを避けて再現する
- `is_full_width(&str)->bool`、`is_certain_wide_glyph(&str)->bool`

公開入力はRustの整形式文字列と整数。TSの任意objectのcause、NaNや非整数長、孤立surrogateを含む入力全体を受理するFFIではない。要約の出力は非整形式UTF-16も保持できる。

### Fixture
- root: `schema_version`, `source_commit`, `oracle_runtime`, `sources`（src/distのSHA256）、`error_codes`, `identifiers`, `csv`, `sql`, `summaries`, `widths`
- 各caseは合成inputとexpected（resultまたはcode/message）を持つ。summaryのexpectedだけはu16配列。実機情報・環境変数・ローカル利用者pathは記録しない
- generatorは引数 `<source-root> <output-json>` を受理し、sourceのclosed unionとcompiledの純粋関数だけを読む。src/dist双方のhashで、未ビルド変更との違いも後から確認できる
- generatorは旧版のNode環境でのみ明示実行する。Rust試験はinclude_strとdev dependencyのserde_jsonでfixtureを読み、generatorを起動しない

## 振る舞いの詳細
- 識別子: BOMをtrimするがNELをtrimしない。大文字化の複数文字展開後に長さを数え、数字始まりも許可する。エラーの案内は原版と一致させる
- CSV: 引用・二重引用符・行全体のquote有無・物理行番号を別状態にする。先頭BOMは1つだけ除去し、CR/LF/CRLFの原版の数え方を維持する。引用を勝手に修復しない
- SQL: UTF-16 unit列で引用・コメント・語と深さを走査し、深さ0の`;`だけで分割する。CURSOR/HANDLER FOR、FOR EACH ROW等をループと取り違えない。構文エラーはホストに任せ、閉じ忘れを勝手に修復しない
- SQLの文字列sliceは入力の有効な境界を保つ。summaryは平坦化・先頭コメント除去・fallbackの後にUTF-16 unit単位で切る。0/負の長さも原版の結果を比較する
- 幅: 2つのrange表を独立して保持する。一般Unicode幅や他方の判定で補完しない。空文字false、先頭だけを判定する

## ドメイン固有の考慮
- CONNECT_FAILEDは接続失敗の語彙であり、設定・認可や上限の代用にしない。error型と共通処理をbase以外へ複製しない
- 今回の対象は当PJの純粋処理。ACSに依拠するdevice-envや新たなprotocol判断を混ぜない。base全体／全移植の完了とはしない
- 新libraryの実行時依存はゼロ。serde_jsonは試験だけ。通常の試験は依存取得後にofflineで実行できる

## エラー処理 / 異常系
- 不正identifier／CSVはCONFIG_ERROR。fixtureのエラーmessageも合成値で独立に比較する
- 不明ErrorCodeはNone、暗黙fallbackなし。CSVの空入力・引用不正、SQLの閉じ忘れや余分なENDを境界として扱う
- generatorで秘密設定やホストへアクセスせず、通常試験でネットワークを使わない

## 受け入れ基準との対応
- AC1: source ErrorCode unionから採った集合fixtureとRustのALL/parse/as_str、標準Error sourceを照合する
- AC2: source関数へBOM/NEL/長さ/Unicode展開を渡した期待値をJSON化しRustと比較する
- AC3: source CSV関数からBOM/引用/物理行/異常を採取し、Resultのcode/messageを比較する
- AC4: source SQL関数から複合文・コメント・補助文字と整数長の期待値を採り、SQLとoffset、summary unit列を比較する
- AC5: sourceの範囲境界と空／先頭／補助文字の期待値を採り、Rustの独立2表と比較する
- AC6: generatorの記録とfixture provenanceを点検し、`cargo test -p ts5250-base --offline` が旧版やNodeなしで成功することを確認する
- AC7: LinuxとWindowsでcargo fmt/clippy/testを実行する。既存のnative smokeは変更後のworkspaceから確認し、親の部分完了項目と出所を同期する
