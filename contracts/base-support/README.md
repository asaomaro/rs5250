# base追加機能の契約

`fixtures.json` は原版baseのpure関数へ合成入力を渡した記録です。ホスト接続・利用者設定の読み取りは行いません。原版commit、31個のsrc/dist/declaration/packageの相対pathとSHA-256、採取時のNode版を保存しています。

原版参照環境で再採取するときだけ実行します。出力の親は既存、出力先自体は未作成で、移行元の外を指定してください。既存先への上書きとsymlink先は拒否します。

```sh
node reference/base-support-oracle/generate.mjs ../ts5250 /tmp/base-support-new-snapshot
cmp contracts/base-support/fixtures.json /tmp/base-support-new-snapshot/fixtures.json
```

通常の製品・Rust試験は採取器を起動しません。依存crate取得後は以下で保存済み契約を検証できます。

```sh
cargo test -p ts5250-base --offline --locked
```

| 領域 | 保存内容 | Rust再生 |
|---|---|---|
| 装置 | 48設定、参照identity14観測 | 48設定。JS object identityは対象外 |
| フォント | 全7候補・stack・選択12件 | 全件 |
| socket | 18code×7messageの126件 | 119件。null code7件はJS実行観測のみ |
| keepalive | 100入力 | 数値/未指定75件。宣言外container/field25件はJS観測のみ |
| logger | 52操作、70events、各操作factory回数/結果 | 全操作・全event |
| logger例外/再入 | 例外10観測、同期再入2件 | 再入eventsを比較。Rust panicは別試験 |

stringはUTF16 unit、undefined/null/非finite/負0はtagで保存します。nested bindingsにも同じ表現を使い、JSONへの変換で値を修復・欠落させません。fixtureのbindings keyは合成ASCIIです。JS property descriptor/prototype/function/symbolや任意JS objectのRust FFI再現を検証した記録ではありません。

Rust固有の任意型・live共有・thread・callback/旧値Drop再入・panic回復は、有限deadlineの子プロセスで検証します。private lockのpoison回復はunit試験です。試験件数へ子probeやfixture行数を重複加算しません。

装置属性のACS根拠は [数値証拠](../../.aidev/works/20261114-native-base-support/acs-evidence.json) と [自作probe](../../.aidev/works/20261114-native-base-support/acs-probe.md)。1399のraw65535→NVT32000を含め2経路で確認しました。ホスト接続やlegacy alias全設定のACS互換を意味しません。[Rustの境界と後続](../../docs/reference/base-support-compatibility.md)も参照してください。
