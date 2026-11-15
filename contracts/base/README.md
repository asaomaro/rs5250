# baseの試験と履歴資料

現在の契約はnative Rust APIと[通常試験](../../crates/base/tests/contracts.rs)です。旧Nodeの型・例外文言・UTF16 offset・JSON形との全一致を合格条件にしません。

SQLは`String`とUTF-8の`byte_offset`、要約上限はUnicode scalar数です。CSV・識別子・エラー・幅判定の機能を直接検査します。base全体の現在のAPIは[base手順](../../docs/reference/base-support-compatibility.md)を参照してください。

```sh
cargo test -p ts5250-base --all-targets --offline --locked
```

このdirectoryの旧`fixtures.json`と`reference/base-oracle`は過去の観測資料です。通常base試験は読み込まず、Nodeや再採取器を起動しません。旧値は新APIの互換受付や初回移行の要件ではありません。採取時の出所は[旧work](../../.aidev/works/20261114-native-base-primitives/research.md)に残します。
