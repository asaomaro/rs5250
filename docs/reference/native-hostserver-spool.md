# IBM iのスプール一覧と本文取得

`ts5250-hostserver` の `client` featureを使います。公開型は `ts5250_hostserver::client` と `ts5250_hostserver::spool` にあります。

| 入口 | 用途 |
|---|---|
| `CommandClient::list_spooled_files` | 認証ユーザー自身を既定に、ユーザー、出力待ち行列、状態、書式、利用者データで絞り込みます。確定した行と閉鎖結果は `ListResult` で確認します |
| `PrintClient::open` | 認証済みの `Service::Print` 接続を取り、サービスCCSIDとNLV、サーバー属性を交渉します |
| `PrintClient::retrieve_spool_attributes` | `SpoolId` が指すスプールの形式、利用可能バイト数、作成ジョブCCSIDを取得します。追加属性のwire値は属性IDを指定して参照できます |
| `PrintClient::read_spooled_file` | 非変換の本文を取得します。受理したバイト、EOFまたは失敗、ホストによるハンドル閉鎖の確認をそれぞれ返します |
| `PrintClient::retrieve_waiting_message` | 応答待ちの有無を確認します。待ちメッセージがある場合は、その接続を借用する `WaitingMessage` を返します |
| `WaitingMessage::answer` と `PrintClient::delete_spooled_file` | 応答トークンを消費した一回の返信、または完全修飾IDを指定した一回の削除。肯定、拒否、未送信、完了不明を返します |

`SpoolId` はファイル名と正の番号、ジョブ名・ユーザー・6桁番号、作成元システム、作成日と時刻を保持します。一覧は対象に対応する完全なIDを返します。ワイルドカードや先頭・末尾を選ぶ特殊番号は本文・応答・削除のIDには使えません。

本文は既定で16 MiB、1要求32 KiB、4096読み取り要求、送受信の合計32 MiBが上限です。`SpoolReadOptions` で上限を下げられます。接続のフレーム上限も適用されます。開設から閉鎖まで同じ接続と絶対期限を使います。閉鎖には送受信合計と別の枠があります。利用可能バイト数はメタデータです。`SpoolTransferEnd::Eof` を確認してから完全な本文として扱います。途中まで取得した本文も `body()` で参照できます。

`SpoolReadResult::decode_scs` はEOFを確認した `*SCS` の本文に、指定CCSIDまたは作成ジョブのCCSIDを適用します。復号には別途 `ScsLimits` を渡します。復号結果のページと `truncated_tail`、スプールの閉鎖状態は独立しています。Print接続のローカル終了は `PrintClient::close` です。

待ちメッセージの本文と既定返信は明示アクセサで参照します。返信にはサービスCCSIDで符号化後4096バイトのローカル上限があります。ACSと同じく、二重引用符で始まる入力はそのまま送り、それ以外はASCII小文字を大文字にします。送達や完了が不明なら接続を退役させます。返信と削除の結果を自動再試行で確定する経路はありません。

## 合成試験と読み取り専用の実機確認

次の手順は [Program検証用の共通ハーネス](native-hostserver-program.md#node不要の別process-harness) を使います。接続情報は外部の明示環境プロバイダーから渡します。

```sh
cargo build -p ts5250-hostserver --features client --examples --offline --locked
cargo test -p ts5250-hostserver --features client --all-targets --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/hostserver-program-live.py \
  --binary target/debug/examples/hostserver_program_probe --scenario spool \
  --security plaintext --env-prefix VERIFY --repeat 2
```

WindowsではWindowsネイティブのexeとPythonを使います。

```powershell
py -3 -I scripts\hostserver-program-live.py --binary .\target\debug\examples\hostserver_program_probe.exe --scenario spool --security plaintext --env-prefix VERIFY --repeat 2
```

`--scenario spool` はQGYの `*CURRENT` で取得した先頭1件が認証ユーザー自身の所有であることを照合します。一覧の閉鎖後にPrintへ認証し、完全修飾した同じ対象のSCS属性と応答待ち無しを確認します。その条件が揃えば最大64 KiBの本文を読み、EOF、スプールハンドルの閉鎖、既定で作成ジョブCCSIDを用いたSCS復号、Print接続のローカル終了までを検証します。失敗後の反復は中止します。証跡には確認済みの段階、本文サイズの区分、結果の固定分類だけを出力します。返信・削除の肯定と拒否は固定対向で検証します。
