# SCSの合成契約

このディレクトリは、原版SCSの観測値と、ACS根拠による独立した修正目標を分けて保存します。通常のRust製品・ビルド・試験は原版、Node.js、ACSを起動しません。

| ファイル | 内容 |
|---|---|
| [fixtures.json](fixtures.json) | 原版のpure decoder/report/HTMLへ合成入力を渡した観測値 |
| [corrections.json](corrections.json) | 原版の観測値から作らない、既知差39ケース・262チェックのnative目標 |
| [eof-corrections.json](eof-corrections.json) | 全1,132 EOF入力の処理済みprefix・SPCCと、次ジョブを含む独立目標 |

実採取スプールのバイナリー・本文・識別子は含めません。Rustの公開型と未完了範囲は[互換範囲](../../docs/reference/scs-compatibility.md)を参照してください。

## 原版の観測範囲

`fixtures.json`は移行元commit `c4b69ea4dd84aedf6a016b81a8656806d6867157`、Node `v26.13.1`で採取しました。base/ebcdic/scsの追跡srcと対応するdist・宣言、package.jsonの計108ファイルについて、相対pathとSHA-256を`sources`へ保存しています。

| 領域 | 保存件数 | Rustで比較する範囲 |
|---|---:|---|
| decoder | 1,653 | 正規原版466、意図した差1,183の計1,649を実行。Rust型外4件を除外 |
| report | 729 | 正規原版691。JS型外38件を除外 |
| HTML | 50 | 正規原版38、意図した差7。JS型外5件を除外 |
| primitives | 32 | JS for-ofとtrimのUTF16境界・空白集合 |

scopeの意味は次のとおりです。

- `original_replay`: 原版と比較する公開値。decoderの比較では追加paintを除くlegacy投影を使います
- `intentional_correction`: 原版の旧結果を残す記録です。Rustの正解を原版から捏造したものではありません
- `js_observation`: Rustの閉じた型に無い値や呼出しです。削除せず、親T13の外部提供形態/FFI境界へ残します

decoderの意図した差1,183件は、EOF 1,132件とその他51件です。少数の修正例だけで全EOFを検証したことにはせず、各EOF入力と次のsentinelジョブを同じdecoderへ渡して比較します。未対応CCSIDもtyped入力に含み、元の原因・CCSID・エラー文言を比較します。

HTMLは旧goldenとのbyte一致を主張しません。変更しない本文・metadata・control等の全体を比較し、分けたCSS/layout/glyphの変更は個別の期待値で検証します。[HTML契約試験](../../crates/scs/tests/html_contracts.rs)が比較範囲を所有します。

## 値の保存形式

文字列とobject keyはUTF16 unit配列です。意味上のJS numberは16桁hexのIEEE754 `bits`を正典とし、有限の`value`やNaN/Infinity/負0の`special`は説明情報です。NaN payloadもJSONのnullへ変換しません。入力byte・unit配列や件数は構造上の整数です。

objectはキー順を揃えた`entries`で、propertyの欠落と値`undefined`を区別します。配列は`items`、または`encoding:"rle"`・`length`・`runs:[{count,item}]`です。RLEは順序も値も変えず、展開した値が圧縮前と一致することを確認しています。holeは値として読むときのundefinedへ写します。descriptor・prototype・holeの存在identity・任意JS objectの全面再現は、この契約に含めません。

修正目標側はnativeの投影形式です。文字はunit配列、optionalは未指定を保持し、配列中の欠損値はnullで表します。数値目標は正確に表せる整数・半整数を使い、JSONの整数/浮動小数表現の違いで不一致にしません。

## ACSの独立目標

[判断記録](../../.aidev/works/20261114-native-scs/decisions.md)のD4/D6/D8/D10/D17と、[ACS数値証拠](../../.aidev/works/20261114-native-scs/acs-evidence.json)を根拠にしています。ACSの独占ソースやコメントは同梱しません。

EOFは明示CCSID 939で、実ACSを別起動2回実行して同じ観測値を得ています。1,126件は正常停止、6件はbounds例外でした。6例の例外をRustで再現する目標にはせず、確認した処理済みprefix/SPCCと、安全な不完全命令の未適用・既処理本文保持を目標にします。次ジョブsentinelでSPCC継承も比較します。条件と手順は[EOF probe記録](../../.aidev/works/20261114-native-scs/eof-probe.md)にあります。

このデータは全ACS設定・全SCS書式・実紙の一致を示すものではありません。

## 試験と再採取

依存crateを取得済みなら、通常の比較はNodeなしで実行できます。

```sh
cargo test -p ts5250-scs --offline --locked
```

原版参照環境で再採取するときだけ、隔離した採取器を明示実行します。

```sh
node reference/scs-oracle/generate.mjs ../ts5250 /tmp/scs-new-snapshot
cmp contracts/scs/fixtures.json /tmp/scs-new-snapshot/fixtures.json
```

リポジトリルートから実行します。出力の親は既存、出力先自体は未作成で、移行元の外を指定してください。既存先・symlink先への上書きを拒否し、採取計算の成功前には出力先を作りません。親環境はPATH/SYSTEMROOT/WINDIR以外を引き継がず、pure compiled関数だけを呼びます。同じ原版・dist・runtimeで2回採取してbyte一致を確認しています。原版やNode版が変わった再採取では、出所と値の差を確認してからbaselineへ反映してください。

このCLIは`fixtures.json`だけを生成します。独立ACS目標2ファイルを旧実装から再生成する経路ではありません。通常build/testから採取器を呼ばず、利用者設定・秘密・実機へ接続しません。
