# baseのnative API

`ts5250-base`はI/Oを持たず、runtime依存はありません。共通エラー、CSV・SQL・識別子・幅判定、装置属性、keepalive値検証、フォント候補、共有ログを提供します。[現在の変更・検証記録](../../.aidev/works/20261115-native-fresh-install/task-results.md)と[公開module](../../crates/base/src/lib.rs)を参照してください。

- SQLは`SqlStatement { sql: String, byte_offset: usize }`。offsetは原文のUTF-8 byte位置です。要約は`String`、上限はellipsisを含むUnicode scalar数で、0なら空文字列です。空白はRustのUnicode whitespaceを使います
- socket説明は`describe_socket_error(Option<&str>)`と`with_socket_hint(&str, Option<&str>)`です。未知codeへ推測の説明を加えません
- `device_env_for`は対応CCSIDの装置属性を値で返し、未知はNoneです。codec aliasと装置設定の分類は別です
- `tcp_keep_alive_args(TcpKeepAliveOptions)`は省略時60000/1000ms・10回。時間は1000〜32767000msの1000倍数、回数は1〜127です。非finite・小数・範囲外を拒否します。実socketへの適用はtransportの責務です
- `evidence_fonts`は7候補のid/label/stackを提供します。未知選択のindexは0で、実フォント導入を検出するAPIではありません

## ログ

`LogContext`は`BTreeMap<String,String>`の不変snapshotです。`with`は新しいcontextを返します。`child_log(context)`と`LOG`はbase内の一つのoptional sinkを共有します。

`LogSink::enabled(LogLevel)`と`log(level, &LogContext, &str)`を実装し、`set_log_sink(Arc<dyn LogSink>)`で設定します。未設定または`reset_log_sink()`後は無出力です。取得済みLoggerも次callから現在のsinkを使い、有効判定と出力には同じsink snapshotを使います。callbackと旧sinkのDropは共有lock外で実行し、panicは伝播、内部lockのpoisonは回復します。出力先・flush・監査寿命はsink側の責務で、診断出力はstderrへ送ってください。

```sh
cargo test -p ts5250-base --all-targets --offline --locked
cargo clippy -p ts5250-base --all-targets --offline --locked -- -D warnings
```

fresh-install T1ではLinux/Windows各12試験が成功しました。loggerの期限付き子probeはcargo件数と別に管理します。実端末・アプリ監査・macOSの検証を意味しません。旧Any/live bindings・factory logger・UTF16 message APIと旧fixture照合は撤去済みです。[過去の観測資料](../../contracts/base-support/README.md)は現在の公開契約ではありません。
