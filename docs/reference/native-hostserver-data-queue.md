# IBM i データ待ち行列のネイティブ操作

`ts5250-hostserver` の `client` featureを使います。`Client::connect` で認証した `Service::DataQueue` 接続を、システムCCSIDを指定した `DataQueueOptions` とともに `DataQueueClient::open` に渡します。サービス交渉を確認した接続で操作し、使い終えたら `close()` でローカル接続を閉じます。

| 入口 | 処理 |
|---|---|
| `attributes` | 順序とキー長、最大エントリー長、送信者・保存の設定、説明 |
| `peek`、`receive` | 条件に一致したエントリーの参照または消費、空、拒否または失敗 |
| `send`、`create` | エントリーの追加、新しい待ち行列の作成 |
| `clear_all`、`clear_key`、`delete` | 全エントリーの消去、指定キーの消去、待ち行列の削除 |

`DataQueueName` はライブラリーと行列の2つの正確な名前を受け取ります。`DataQueueSelector` で非キーまたは生キーと検索条件を明示します。`DataQueueWait` の即時・正の秒・ホスト無期限は、`DataQueueOptions` で指定するローカル操作期限から独立しています。`DataQueueRead::Empty` は空の応答です。エントリーが返った場合は、0バイトの本文も存在する値として取得できます。

本文は最大64,512バイト、キーは1〜256バイトです。本文・キー・送信者・説明・診断の内容は、それぞれの明示的な借用メソッドで取得できます。変更は確認済みの肯定、拒否、未送信、結果不明を返します。消費や変更の応答を確認できず接続を閉じた場合は、ホスト上の効果は未確定です。再接続や再送は呼出側の明示操作です。

## 読み取り専用の実機確認

`VERIFY_DATA_QUEUE_NAME` に、新規の認証ジョブで存在しない待ち行列名を指定します。ライブラリーはジョブ固有の `QTEMP` に固定されます。名前はIBMオブジェクト名形式で、ライブラリーとの組やパスを渡す欄はありません。`VERIFY_DATA_QUEUE_CCSID` にはシステムのCCSIDを指定します。接続情報は既存の [Program検証の環境変数](native-hostserver-program.md#node不要の別process-harness) を使います。

```sh
cargo build -p ts5250-hostserver --features client --example hostserver_program_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/hostserver-program-live.py \
  --binary target/debug/examples/hostserver_program_probe --scenario data_queue \
  --security plaintext --env-prefix VERIFY --repeat 2
```

WindowsではWindowsネイティブのexeとPythonを使います。

```powershell
py -3 -I scripts\hostserver-program-live.py --binary .\target\debug\examples\hostserver_program_probe.exe --scenario data_queue --security plaintext --env-prefix VERIFY --repeat 2
```

1回の検証で、サービス交渉、不在の属性応答、同じ接続上での即時かつ非消費のpeekの不在応答、ローカル終了を確認します。属性応答で対象の不在を確認できなければ、その時点で終了します。反復はそれぞれ新規プロセスで、失敗した回で停止します。レシートには確認済みの工程と固定の失敗分類を含みます。正の属性とエントリー、消費、変更は固定対向で検証します。
