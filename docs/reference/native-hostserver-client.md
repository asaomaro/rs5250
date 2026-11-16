# Native hostserver client

## ライブラリAPIと境界

`ts5250-hostserver`の既定はpureコアだけです。`client` featureでTokio上のDNS/TCP/TLS接続を追加します。runtimeは呼出し側が用意し、ライブラリは内部runtime・自動再接続・自動再送・poolを作りません。

| API | 責務 |
|---|---|
| `Host::new` / `ClientConfig` | 明示接続先、serviceごとの探索/port、明示平文またはCA付きTLS、typed期限と予算 |
| `Client::prepare` | 同期system DNS設定とOS RNG readiness。8byteの準備値は消去し、接続seedへ再使用しない |
| `Client::attributes` | 資格情報を使わない属性取得と正常close |
| `Client::verify_signon` | 所有Credentials/任意factorで認証し、所有SignonReplyを返してclose |
| `Client::connect` | Central/File/Print/Database/DataQueue/Commandのseed/start認証から単独所有Connectionを返す |
| `Connection` | 返答metadata、service、明示peer参照、消費する`close`。Clone/公開汎用byte送信は提供しない |

TLSは`TlsTrust::from_der`へ明示CAを渡し、元hostの名前/IP SAN・鎖・時刻をrustlsで検証します。CRL/OCSPの失効照会は設定していません。検証off/custom verifier/平文fallback/OS trustや秘密設定の自動探索はありません。最初のpeer IPを属性/mapper/service間で固定し、TLS検証名は元hostを維持します。

mapperは既定449、ASCII service名とTLS時の`-s`、固定5byte応答です。無効portを拒否し、別の既定portへfallbackしません。signon属性/seed/start/EndJobはraw相関0、通常signonは1からchecked counterです。EndJobは確認済み4種のみ送信しACKを待ちません。File/Print/DataQueueはsocketを閉じます。

futureや応答途中のreadだけをdropした場合もsocketを破棄し、途中の接続を再利用しません。書込試行後は`PossiblySent`、完全に解釈した返答は`ReplyReceived`として、未送信と区別します。runtimeの協調実行が前提であり、poll停止・同期準備・固定CPU処理/OS schedulingの即時中断は保証しません。

既定frame32MiB/4096CP/64診断、exchange64frame/計32MiB、CA256枚/各64KiB/計4MiB、DNS返却32IP/server32/task8、host253byte、typed期限は最大24時間です。wire上限は縮小できます。allocation admissionで可能な箇所を`try_reserve`しますが、依存内部buffer・OS copyやOOM abortまで回復可能とは主張しません。

Credentials/factor/substituteは送信後、reply待機前に破棄します。reply/Connection/errorのDebug/Displayは秘匿表示、本文は明示borrowだけです。caller/暗号依存/OSの全copy消去は保証しません。sign-onの日付3CPは最低7byte prefixと未知尾部を保持します。

DDM専用bootstrap、HOSTCNN、token方式、SQL/IFS等の業務操作、HTTP/MCP/永続設定/新UI結線は後続の別責務です。接続成功で上位の認証・所有・信頼設定の境界を迂回しません。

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

probeはcurrent-thread Tokio runtimeを所有します。各操作にはclientの絶対期限が適用されます。connectのbootstrapと、その後の明示closeはそれぞれ独立した期限を持ち、合計がtimeout_ms以内であるという契約ではありません。全要求の操作数と各操作の時間は有界ですが、同期準備・固定CPU処理・OS schedulingまで強制中断する保証ではありません。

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

## 統合検証と後続への引継ぎ

T8の日付修正3399fcf後のT7で、次を確認しました。default/client/no-defaultは重なる構成で、件数を合算したunique coverageではありません。Node無しの行も同じcompiled試験の再実行です。

| 構成 | Linux | Windows |
|---|---:|---:|
| workspace default | 480 | 479 |
| workspace＋hostserver/client | 524 | 523 |
| 同client成果物をNode無しPATHで再実行 | 524（55成果物） | 523（55成果物） |
| hostserver no-default | 55 | 55 |

各行はfail/ignoreとも0。fmt、workspace build、必要examplesの事前build、両feature行列のclippyも成功しました。Node/npm/npx無しPATHと新targetでclient examplesを両OSでcold buildしました。これは全GUI workspaceのcold buildではありません。

Linux専用XvfbでHTTP/Tauri起動5scenarioとSCS4case85step/7font候補、Windowsで現行launcher5scenarioとhelper型検査を確認しました。Windows standalone停止は強制終了でありCtrl+Cのgraceful停止とは扱いません。Windows SCSのtrusted-inputはdisplay-input workの既存検証で、T7で再実行したとは扱いません。

許可済み実機へ、rootがACS同梱JTOpen／Native Linux／Native Windowsの3経路を各2反復しました。各回の単独sign-onと全6serviceの認証接続・正常local closeが成功しました。高位JTOpenには独自の追加sign-on/cache手順があり、wire同一性の比較ではありません。業務要求・host資産の作成変更は行っていません。実資格情報/実reply/seed/date/identifier/digestは追跡せず、閉じた成功分類だけを保存しています。

初期Native signonは日付CPのexact7検査で失敗しました。Source原典、本文を残さない2実接続の構造観測、2fresh JVMの33合成条件で訂正し、T8の回帰・変異を通してから上記の実機確認をやり直しています。初期失敗は消していません。

証跡はworkの`t7-verification.json`、`t7-live-verification.json`、各OS matrix/smoke receiptとT3〜T8の個別変異記録です。正式testは6AC pass、正式reviewはmust/should/nitとも0で通過しました（test-result.md/review.md/walkthrough.md）。親T3はlocal deliver時に同期し、途中push/PRは行いません。後続serviceはcrate内の所有frame/exchangeとこの認証済みConnectionを実consumerへ結び、bootstrapやtransportを複製しません。DDM専用bootstrap/HOSTCNN/token/業務操作、新UI・HTTP/MCP・設定保存は後続です。

実機TLS、macOS実機、date尾部の意味、WindowsでOS自体が発生させるpartial-writeの実観測、OS IME/clipboard/実印刷/PDF/長時間運転は未確認です。T3のpartial-writeは明示したtest-only adapterによる故障注入で、native OS現象として数えません。
