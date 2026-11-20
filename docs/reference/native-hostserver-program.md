# Native hostserver program と検証手順

`ts5250-hostserver` の pure `program` と任意 `client` feature で、command、通常program、service procedure、定義取得／型付きCL、非program message queue、PCMLを利用できます。送受信は一つの認証済み `CommandClient` が所有します。アプリ起動にNode.jsやPythonは不要です。以下のPythonは開発・実機検証専用です。

新規native APIと閉じた検証形式を扱います。旧Node API・設定・JS値の互換層、初回移行、利用者の既存ファイル探索はありません。HTTP／MCP／永続設定／UIへ業務操作を公開する機能は後続です。

## Rust API の入口

| 入口 | 現在の責務 | 詳細 |
|---|---|---|
| `program::{names, limits, values, wire}` | 用途付き名前、能力、消去所有値、事前検査・予算、raw返信／診断 | [値とwire](native-program-values.md) |
| `Client::connect(Service::Command, ..)` → `CommandClient::open` | 一つの認証済みCommand接続、属性、通常counter、操作guard | [native client](native-hostserver-client.md) |
| `run_command` / `call_program` / `call_service` | 事前完成した要求を同じ会話で送り、raw／typed／host RC／API error／整数／errnoを分ける | [service ABI](native-program-values.md#serviceの7prefixと結果) |
| `retrieve_definition` / `run_defined` と `*_with_policy` | 二要求の定義取得、型付きCL構築、明示した接続内snapshot利用 | [定義とCL](native-hostserver-client.md#定義取得型付きcl接続内snapshot) |
| `receive_message` | 一要求のQMHRCVM、明示selector／key／wait／action、empty／partial／Remove key無効 | [queue](native-hostserver-client.md#message-queue受信) |
| `list_objects` / `list_users` / `list_jobs` | 認証済み接続上でQGYの一覧取得・閉鎖 | [一覧](native-hostserver-lists.md) |
| `program::pcml` / `execute_pcml` | schema compile、native input、通常program／serviceへの一要求、raw keeperとtyped結果 | [PCML](native-pcml.md) / [実際にbuildする例](../../crates/hostserver/examples/pcml_native.rs) |

`OperationError::Input` はその操作の未送信拒否、`Conversation` は期限・I/O・構造等で閉じた会話です。有効なhost拒否やtyped拒否はraw付き結果として返る場合があり、`disposition()` と `delivery()` を別に確認します。型解釈成功、RC0、整数0、errno0、local close成功だけから業務完了やremote job終了を推定しません。

値／frame／snapshot／PCMLの所有と累積Budget、絶対期限、取消、cache無効化は既存ownerに集約しています。高位処理のために別socket、別の認証、暗黙の再送を作りません。一般Rust APIは強い低位能力で、上位の認証・所有・信頼設定の認可を代替しません。

## 事前buildと通常検証

Linux:

```sh
cargo build -p ts5250-hostserver --features client --examples --offline --locked
cargo test -p ts5250-hostserver --features client --all-targets --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
```

Windowsはnative MSVCの成果物とnative Windows Pythonで実行します。別のtarget-dirを使った場合は、その `debug\examples` を指定してください。

```powershell
cargo build -p ts5250-hostserver --features client --examples --offline --locked
cargo test -p ts5250-hostserver --features client --all-targets --offline --locked
.\target\debug\examples\hostserver_program_probe.exe --self-check
py -3 -I scripts\tests\test_hostserver_program_live.py
```

`--self-check` はstdinを読まず、固定PCMLの3 program、各シナリオの入力・要求の準備を検査します。出力は `version,scenario,ok,network,pcml_programs` の5項、`scenario="self_check"`、`network=false` です。runtime、DNS、RNG readiness、接続、認証、実機、GUIの成功にはしません。通常Cargo／合成child試験にNode・Java・ACS・実ホストは不要です。

## compiled probe の閉じた入力

`hostserver_program_probe` の通常モードはstdin一つの完全JSONです。unknown／duplicate／null／数値型違い／末尾の別JSONを拒否し、全入力・資格情報・固定schema・最大出力を検査してからruntimeとclientを準備します。

| 必須field | 形式 |
|---|---|
| `version` | unsigned整数1 |
| `scenario` | `read_only`、`queue`、`lists`、`spool`、`ifs`、`data_queue`、`ddm` |
| `config` | [既存native検証config](native-hostserver-client.md#入力)。hostはUTF8 byte配列、securityとCAは明示 |
| `user`, `password` | UTF16 unitの整数配列。孤立surrogateを拒否し、native資格情報型で検査 |
| `operation_timeout_ms` | unsigned整数1..30000。各操作のlocal期限 |

任意 `factor:[u16...]` は欠落と空を区別します。nullや空factorは拒否です。passwordの空配列をschema側で一律拒否せず、交渉したpassword levelに固有の制約はnative側で判断します。`queue` は固定の検証名を使います。`data_queue` と `ifs` の入力はそれぞれの検証用対象に限定します。`ddm` は `ddm_ccsid` を必須とし、`config.ports.ddm` で専用ポートを明示できます。

stdinは1MiB、stdoutは64KiBです。最後のwrite／flushで部分出力が残る可能性があるため、受信側は完全JSONと終了codeの両方を検査してください。

| exit | 意味 |
|---:|---|
| 0 | 選択scenarioの比較・必要cleanup・local closeがすべて成功 |
| 1 | 接続／host／API／typed／比較／cleanup／closeの失敗。閉じたmetadataを返す |
| 2 | 入力拒否。固定 `{"version":1,"error":"invalid_request"}`。不正引数はstdinを読まず固定stderr |
| 3 | local I/O／runtime／publication失敗。完全receiptとして採用しない |

### read_only

同じ会話で現在job、標準programの存在検査、PCML job、通常serviceとPCML serviceの2getter、RTVJOBAのcommand定義取得、snapshot利用の型付きCLによる既知拒否control、最終jobを検査します。通常は11step／12業務要求、属性相関1、業務相関2..13、EndJob相関0です。

通常のCHKOBJ存在検査は成功を必須にします。型付きCLは無引数 `QSYS/RTVJOBA` を構築・送信し、非CL環境での既知 `CPD0031` 拒否を検査します。非zero wire RC、既知Supported診断のID一致、Ready、cached snapshot、完全返信を全て満たす `expected_host_refusal` だけがこのstepの成功です。任意のhost拒否を成功へ変えません。型付きCLによる業務成功は未確認であり、拒否後の最終同job比較とlocal closeを別に検査します。CHKOBJの実定義に含まれる未対応Depを無視する処理はありません。

job identityの42byteとgetter整数はRAM内だけで比較します。fresh run間やSource／Linux／Windows間のjob同値は要求しません。getter0も正常で、errnoは独立した符号付き整数です。標準定義取得でもhost側がCHOICEPGMを実行し得るため、`read_only` は一般的な無副作用保証やsandboxではありません。

### queue

固定generic名の `QTEMP/VERIFYQ` だけを使用します。事前CHKOBJの完全に既知な診断IDが実job codecのCPF9801に一致するときだけ作成へ進みます。本文substringや未知formatで不在を推測しません。

通常は32業務要求、相関2..33です。

1. 現在job → 不在確認 → CRTMSGQ成功 → job一致
2. own本文3／10／40について、QMHSNDM → SAME二回 → OLD → ANY empty → FIRST SAME → 実受信keyでREMOVE → empty
3. emptyのhost wait1秒とlocal観測範囲 → 削除直前のjob再一致 → DLTMSGQ一回 → 不在確認

受信はCCSID65535を明示し、DataをRAM比較します。Text fallback／暗黙trimをしません。send keyからreceive keyを推測せず、REMOVE返却keyは無効のままです。host waitが1秒でも、短いlocal期限を延長しません。

作成成功、作成後job一致、Ready会話、削除直前job一致がすべて揃うときだけ同じsocketで削除します。main失敗でもこの条件ならfinally cleanupを行います。作成未確認、job不一致／未確認、会話破損、取消では削除・別接続・再送を行わず、remote結果不明を残します。既存queueを削除しません。

receiptは `ownership={creation,job,remote_unknown}` と `cleanup={attempted,job_checked,ok,deleted,absence_confirmed,reason}` をmain／local closeから分離します。作成確認後は削除してもcreationはconfirmedのまま、deletedとabsence_confirmedも別です。main失敗＋cleanup成功は正当な失敗結果です。本文、key、実job名、資格情報、接続先、digestを含めません。

### lists、spool

QGYのオブジェクト・ユーザー・ジョブの確認は `lists` を使います。認証ユーザー自身のスプールを読み取る場合は `spool` を使います。対象と確認手順を各文書に示します。 [QGY一覧](native-hostserver-lists.md) [スプール](native-hostserver-spool.md)

## Node不要の別process harness

`scripts/hostserver-program-live.py` は標準libraryだけで、trustedなcompiled probeをnative OSの子として起動します。LinuxはPython3.12.3、WindowsはPython3.14.0で検証しました。WSLのPythonからWindows exeを直接管理する方法は受理せず、Windows Pythonを使います。

外部のsecret providerで `VERIFY_HOST`、`VERIFY_USER`、`VERIFY_PASSWORD`、任意 `VERIFY_FACTOR` をそのnative Pythonの環境へ渡してください。harnessは `.env` を開かず、自動探索や既存利用者ファイルのcopyをしません。env名のprefixは `--env-prefix` で明示変更できます。秘密をコマンドラインへ書かないでください。

Linuxでreadonlyを2 fresh実行:

```sh
python3 -I scripts/hostserver-program-live.py \
  --binary target/debug/examples/hostserver_program_probe \
  --scenario read_only --security plaintext --repeat 2
```

own QTEMPの副作用を明示して実行:

```sh
python3 -I scripts/hostserver-program-live.py \
  --binary target/debug/examples/hostserver_program_probe \
  --scenario queue --security plaintext --repeat 2
```

Windows側で同じ環境を明示供給した場合:

```powershell
py -3 -I scripts\hostserver-program-live.py `
  --binary .\target\debug\examples\hostserver_program_probe.exe `
  --scenario read_only --security plaintext --repeat 2
```

TLSは `--security tls --ca-der <明示DER証明書>` を使います。helperはCA16枚／各64KiB／合計128KiBまでで、plaintextとの併用や暗黙trustを拒否します。証明書構文・名前／鎖／時刻の検証はnative probeに任せ、検証offや平文fallbackを用意しません。明示portは `--signon-port`／`--command-port`、省略時はnative clientのmapper経路です。

bootstrapと各操作の期限はそれぞれ既定10000ms、範囲1..30000msです。`--bootstrap-timeout-ms`／`--operation-timeout-ms` で指定します。process全体は `--deadline-ms` の既定60000ms、範囲1..300000ms。終了・pipe回収には別の有限graceがあります。`--repeat` は2..8、異常があれば次runを開始しません。

harnessはstdin EOF、両pipeの保持上限、期限、子とpipeの回収、空のowned cwd、完全JSON、decoded duplicate、整数とboolの区別、固定key／enum／処理順／state／exit整合を検査します。Windowsはstdin送信前のprivate Job Object、Linuxは新sessionで所有します。停止した直接childはreapし、pipeを持つ子孫も停止します。raw stdout／stderr、OS例外、入力断片を転記しません。

結果の `verified` はproducer receiptの成功、`probe_failed` は有効な失敗receipt、`probe_rejected` は通信前の入力拒否です。期限／過量出力／不正receipt等ではreceiptを載せず `outcome="unknown"` とします。`outcome="reported"` や `child_stopped=true` はremote jobの終了ackではありません。正常でも任意業務の無副作用を保証しません。

出力の自由文字列は許さず、invalid出力やstderrは秘密のUTF8／UTF16／JSON形式候補も検査します。固定の公開状態名や数値と秘密が偶然一致する場合は、閉schemaの値を自由本文漏えいと誤認しません。短いsecretの文字列scan、caller／CPython／依存／allocator／OS／registerの全copy消去、OOM回復、同期OS／CPUの即時中断、悪意ある差替binaryのsandbox、POSIX親SIGKILL／OS停止の回復は保証しません。

## 後続ownerへの引渡し

| 後続 | 利用する入口 | 追加で所有するもの |
|---|---|---|
| QGY等のprogram業務 | `call_program`、`program::values`、必要ならPCML | 原典確認済みlayout、業務固有成功判定、open-list等のhandle寿命と同jobの明示close |
| SQL | `Client::connect(Service::Database, ..)` の認証基盤 | 専用database protocol/client、statement/result/transaction。CommandやPCMLで代用しない |
| workflow | `run_defined`／`execute_pcml`／各domain client | step間の所有・取消・remote不明・明示cleanup方針。失敗した副作用要求を自動再送しない |
| spool | Command上のQGY/APIとPrint接続、SCSの既存pure層 | spool/domain情報、list handle、取得、公開認可と印刷の信頼設定 |
| HTTP／MCP／設定／UI | 各native APIと消去owner | 認証・所有・信頼境界、値の受理と露出、秘密保存・表示、操作UI |

以上のdomain固有ABI・protocol・業務成功は未実装または別workの責務です。ACS原典と実機で確定し、旧TSの型／APIを維持するための再輸出やwrapperを作りません。

子単独の合成成功を親の実機・全workspace・Windows launcher／GUI成功へ広げません。[親の統合確認表](../../.aidev/works/20261116-native-hostserver-program/integration-checklist.md)で状態を管理します。詳細証跡は同work子05の `verification/t2`〜`t5-verification.json` とdecisions D5〜D16です。実機TLS、OS由来send-stall、macOS実機、IME／clipboard／実印刷／PDF／長時間運転は、それぞれ確認した事実だけを記録します。

DDMの認証とローカル終了は、専用の `--scenario ddm` を使います。接続先の既定ポートと設定は [DDMの実機確認](native-hostserver-ddm.md#実機での認証とローカル終了) を参照してください。
