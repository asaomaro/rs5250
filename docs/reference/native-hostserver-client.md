# Native hostserver client

## 検証用client probe（schema v1）

`hostserver_client_probe`は、`Client::attributes`、`verify_signon`、`connect`と正常closeを呼ぶ検証用exampleです。業務要求やGUIは提供しません。入力・資格情報・CAはstdinから明示し、probe自身による環境変数・秘密ファイル・旧設定の探索は行いません。DNSが必要な場合のsystem resolver設定とOS乱数準備は、通常のclient APIが担当します。

```sh
cargo build -p ts5250-hostserver --features client --examples --offline --locked
cargo test -p ts5250-hostserver --features client --all-targets --offline --locked
```

blackbox試験は事前buildしたexampleを絶対pathで起動します。WindowsもWindows用成果物を同じtarget-dirへ事前buildしてください。`--offline`には依存cacheの準備が必要です。通常試験は合成loopback peerを使用し、Java・Node・ACS・外部ホストを使いません。

引数は受け付けません。次は通信しない最小要求です。hostはASCII byte配列です。

```json
{"version":1,"config":{"host":[49,50,55,46,48,46,48,46,49],"security":"plaintext","ca":[]},"operations":[]}
```

exit0と`{"version":1,"results":[]}`を返します。

### 入力

トップレベルは`version`、`config`、`operations`の3項目が必須です。JSON整数とfloatは区別し、負数・`-0`・overflow・未知field・重複field・null・余分なJSONを拒否します。optional fieldは欠落時だけ既定値になり、明示nullは受け付けません。

| config field | 契約 |
|---|---|
| `host` | 必須。ASCII byte配列。native `Host`のDNS名／IP検査を適用 |
| `security` | 必須。`"plaintext"`または`"tls"`。失敗時の平文fallbackなし |
| `ca` | 必須。DER byte配列の配列。plaintextは`[]`だけ、TLSは非空の明示CA。最大256枚・各64KiB・計4MiB。全入力1MiB上限も適用 |
| `ports` | optional object。`signon/central/file/print/database/data_queue/command/mapper`だけ。指定値は整数1〜65535。省略したserviceはDiscover、mapper既定449。未知の既定service portへfallbackしない |
| `timeout_ms` | optional integer、1〜30000。指定時はoverallと全stageへ同じ時間を設定。省略時はclient既定overall30秒、DNS/TCP/TLS/handshake各5秒、operation30秒、close2秒 |

operationsは次の閉じた形だけです。

- `{"kind":"attributes"}`
- `{"kind":"verify_signon","user":[u16...],"password":[u16...]}`
- `{"kind":"connect","service":"central","user":[u16...],"password":[u16...]}`

credential操作にはoptional `factor:[u16...]`を追加できます。serviceは`central/file/print/database/data_queue/command`です。user・password・factorはUTF16 unit配列で、孤立surrogateを拒否します。factorの欠落はNone、空配列やnullは拒否です。native資格情報型による正規化・長さ検査も通信前に行います。交渉したpassword levelに固有の不適合は、その後のAPI拒否として返る場合があります。

stdinは1MiB、operationsは64、credential操作は16までです。全JSON、型、設定、全資格情報と最大receipt容量を検査・予約してからclientを準備します。後方の不正入力がある要求では前方の操作も通信しません。空operationsではclient準備も不要です。

probeはcurrent-thread Tokio runtimeを所有します。各操作にはclientの絶対期限が適用されます。全要求の操作数と各操作の時間は有界ですが、同期準備・固定CPU処理・OS schedulingまで強制中断する保証ではありません。

### 出力と終了code

通常出力は`{"version":1,"results":[...]}`です。各結果の`kind`は入力の閉じた操作名、`ok`はbooleanです。

成功結果はRC・parameter/diagnostic数・closedだけに加え、attributesではversion/level/MFA/seedの有無、sign-onではCCSIDとuser/jobの有無、connectではserviceとuser/jobの有無を返します。connectはmetadataを採取してからcloseを待ち、close失敗を成功へ変えません。`closed:true`はlocal接続の終了であり、remote jobの終了ackではありません。

API失敗は固定`error`、`phase`、`delivery`、`closed:true`、`host_return_code`を返します。deliveryは`not_sent/possibly_sent/reply_received`です。host RCやoptional metadataの欠落は出力nullとして保持します。入力nullの拒否とは別の契約です。

準備時のDNS設定／乱数等の環境失敗はexit1、`{"version":1,"error":"prepare_failed","failure":{...固定失敗metadata...}}`です。入力不正と混同しません。

| exit | 意味 |
|---|---|
| 0 | 全操作成功 |
| 1 | API／準備／close失敗。結果は固定metadataだけ |
| 2 | schema・型検証・入力／操作数／出力事前容量の拒否。固定`{"version":1,"error":"invalid_request"}` |
| 3 | local I/Oまたはruntime構築／publication失敗。固定stderr |

引数不正はstdinを読まず固定stderrとexit2です。出力は64KiB以内の完全JSONを組み立てて最後に書きます。最終write/flush失敗で部分JSONが残る可能性があるため、受信側は終了codeと完全なJSONの両方を検査してください。exit3や不完全出力は結果に使いません。

host・peer・user/job・日付・診断本文・資格情報・seed・frame・substitute・digestは出力しません。秘密配列・stdin・UTF16変換は消去ownerで保持し、配列拡張時も旧allocationを消去します。serde内部、caller、OS、暗号依存内部の全copy消去は保証しません。

T6の通常試験はLinux/Windowsで各98件（追加はprivate3/blackbox6）、同じ13成果物をNode無しPATHから再実行して成功しました。pure構成は54件でI/O依存を持ちません。8変異をcompile後のruntime失敗で検出し、コードとexampleを復元しました。T6独立点検は指摘0です。証跡は `.aidev/works/20261116-native-hostserver-client/t6-verification.json`。正式test/review・全workspace・live検証は後続工程で行います。実機TLS・macOS・業務操作・GUIの成功を主張するものではありません。
