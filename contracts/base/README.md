# 共通処理の契約fixture

`fixtures.json` は移行元の純粋なcompiled関数へ合成入力を渡した結果です。実機への接続や設定ファイルの読み取りは行いません。元のcommit、src/dist双方のSHA256、採取に使ったNodeの版を記録しています。

参照環境で明示的に再採取する場合だけ、移行元をビルドしてから実行します。

```sh
node reference/base-oracle/generate.mjs ../ts5250 contracts/base/fixtures.json
```

製品と通常のRust試験はgeneratorを呼びません。fixtureはGitへ保存し、Rust試験が直接読み込みます。依存crateの取得後は `cargo test -p ts5250-base --offline` で検証できます。

ErrorCodeは元のclosed unionから列挙します。CSVと識別子の失敗はcode/messageを含みます。SQL offsetと要約長はUTF-16単位で、要約の期待値は孤立surrogateも保持できるu16配列です。幅判定は元の2表の範囲境界とその前後を観測しています。Rust APIの対象は整形式Unicode文字列と整数長であり、JSの任意の動的型は対象外です。
