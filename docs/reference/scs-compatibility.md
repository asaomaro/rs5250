# SCSのnative APIと検証

`ts5250-scs`は1ジョブのSCS byte列を論理ページへ復号し、自己完結HTMLを生成します。runtime依存はbase/ebcdicだけです。通常build/testにNode・旧repo・ACSは不要です。[公開入口](../../crates/scs/src/lib.rs)、[model](../../crates/scs/src/model.rs)、[現在の検証記録](../../.aidev/works/20261115-native-fresh-install/task-results.md)を参照してください。

## 文字・印字・raw

- `LogicalPage.lines: Vec<String>`は意味本文・コピー値、`PaintGlyph.text: char`は印字1scalarです。`render_spool_html[_with_limits]`は`Result<String,ScsError>`を返します。metadataとfont IDもStringです
- 公開`raw`は各行のUnicode scalarごとのSBCS byteで、UTF-8 byte offsetや物理column配列ではありません。Someの場合はrow数・char数が本文と一致する必要があり、不一致は`InvalidModel`です
- decoder内grid/rawは物理column、paintは印字順のx/columns/rawを保持します。DBCS continuationは公開文字・raw要素を増やさず、行末trim分も公開rawへ出しません。wide上書きで古い本文rawを消し、過去印字rawは履歴へ残します
- 通常行はbody描画、倍率・半桁・重ね・stream幅差や読替え幅差がある行はoptional paintで全履歴を描画します。後から重なる可能性に備え、内部historyは最初から記録します。paint行の本文は透明semanticとして検索・選択に残します
- h/v罫線とSO/SI markは文字と別metadataです。有限の分数座標を保持し、signed罫線は負も許容します。公開描画数値のNaN/Inf、paintの負x・DBCS raw・縦起点不整合は生成前に拒否します。負0は0として出力します

`ScsDecoder::new/with_limits`でcodecを選び、`decode(&mut self,&[u8])`へ全ジョブを渡します。chunkの結合とジョブ境界はcaller所有です。SPCCだけが次decodeへ残り、DBCS/SFSS/SCD状態は新ジョブで初期化します。FFではページを閉じて描画位置を戻し、SPCC/倍率等とjob累積予算は維持します。空入力はページなし、FFは空ページも生成します。

CR/改行/FF、PP、SO/SI・SPCC、TRN/ATRN、SFSS、SSLD、SCD/DGLの同期・位置・印字・罫線を扱います。未完成命令は部分適用せず処理済み本文を保ちます。全SCS書式、完全PrinterSession、実紙一致を実装したという意味ではありません。

`report_line_segs(&str, raw, reading)`と`line_has_alt`はscalar順のrawで読替えます。raw付き文字をUnicode幅だけでDBCS扱いしません。raw無しの通常wideは本文幅表を使い、paintはstream columnsを使います。例: CCSID37の`B5 81 82`は`§ab`、Kana読替えは`vｱｲ`です。

## 予算

decoderは1decode全ページ、rendererは独立した1render全ページで累積し、FFでresetしません。ゼロも有効です。

| ScsLimits | 既定 | 単位 |
|---|---:|---|
| max_input_bytes | 67,108,864 | decoder入力byte |
| max_pages | 4,096 | 出力/描画page（空HTMLの表示placeholderも1枚） |
| max_materialized_cells | 4,194,304 | decoderのgrid cell |
| max_recorded_glyphs | 1,048,576 | 内部全history / HTMLのpaint glyph |
| max_decor_records | 1,048,576 | mark・h/v・RowDecor・pending縦線 |
| max_row_slots | 262,144 | ページの保持行extent |
| max_output_text_bytes | 16,777,216 | 意味本文と公開paint文字のUTF-8 byte |
| max_html_bytes | 33,554,432 | CSS・escape等を含むHTML全UTF-8 byte |

checked算術・確保前検査で拒否し、部分ページ/HTMLを成功として返しません。decoder実体化の固定行/桁上限は32767です。callerが既に保持する入力やallocator capacityそのものの上限ではありません。

## build・実行

```sh
cargo build --workspace --offline --locked
cargo build -p ts5250-scs --examples --offline --locked
cargo test -p ts5250-scs --all-targets --offline --locked
cargo clippy -p ts5250-scs --all-targets --offline --locked -- -D warnings
./target/debug/examples/scs_html_fixture /tmp/scs-main.html main
```

example名は`main/raw-paint/width-mismatch/reading-width`です。HTMLはStringをUTF-8で保存し、旧unit/tag/lossy出力adapterは持ちません。`scs_decode_probe <CCSID>`は明示stdinから最大64MiB+1を読み、native文字列JSONをstdoutへ返す検証入口です。実帳票をログへ出さないでください。

Linux GUIはsystem `/usr/bin/python3`、gi/GTK3/WebKit2 4.1、X11/XtstとDISPLAYが必要です。既存の専用X11 displayを指定して実行します。

```sh
DISPLAY=:99 /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
```

`:99`は例で、利用可能なdisplayへ置き換えてください。T4の成功はuserspace Xvfb専用X11上で、共有WSLg desktopのfocus不成立runは成功扱いにしていません。

```powershell
cargo build --workspace --offline --locked
cargo build -p ts5250-scs --examples --offline --locked
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/scs-html-native-checks.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/scs-html-native.ps1 -BinaryRoot .\target\debug
```

Windows/MSVC成果物はLinuxと別buildです。専用target-dirを使うなら全コマンドと`-BinaryRoot`を揃えます。GUIは両OS直列実行し、trusted入力・focus・document identityの失敗をskip/passへ変えません。

## 確認範囲

T4は両OS各19 Rust試験、共有[manifest](../../scripts/scs-html-native-cases.json)の4case/85stepが成功しました。main28、raw-paint22、width-mismatch13、reading-width22です。7font・両読み・supplementary・semantic selection・paint座標/倍率/縦起点・h/v罫線・空ページ・print CSSを検証しています。位置はdirect Nch rulerで測り、罫線はauthored幅とdevice pixel丸めを区別します。Windowsの最終測定はWebView2 DPR1.5でした。

旧OverGlyph/decor.glyphs/旧描画fallback/GlyphView/RuleLook.pt/JS数値整形は撤去済みです。[独立数値目標と履歴の区別](../../contracts/scs/README.md)も参照してください。実ホスト・OS clipboard・紙/PDF実出力・IME・アプリへのスプール結線・macOSは未確認です。
