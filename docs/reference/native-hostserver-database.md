# Native DatabaseとSQL検証

`ts5250-hostserver` の `client` featureで認証済みDatabase接続を開き、型付きSQL、結果、LOB、トランザクション、取消を扱います。Rustライブラリからの利用を提供しています。HTTP・MCP・デスクトップへのSQL結線は後続です。

## Rustから使う

`Client::connect(Service::Database, ...)` で認証し、`Database::open` に `DatabaseOptions` と期限を渡します。初期属性で要求する自動コミットのモードが拒否された場合はエラーを返します。 `Database::prepare` はSQLと文種別を受け取り、`start_execute` と `start_fetch` は実行前に入力と予算を検査します。返された操作を実行し、行と終端を確認して、`close_result`、`close_statement`、`close` で明示的に解放します。

LOBの位置はバイトまたはGraphicの2バイト単位で指定し、チャンクを有界に読み書きします。書き込みと切り詰めの後は返った長さを確認できます。SQLの主結果、診断、配送状態、後片付けの結果はそれぞれ型で確認できます。`commit`、`rollback`、`set_transaction` は境界に達したことを結果で返します。実際に境界要求を送る前に、この会話のstatement・result・locatorを解放します。保持していたトークンは失効するため、続けてSQLを使う場合は文を準備し直してください。取消は同じ準備済みクライアント由来の別途認証済みDatabase接続を消費し、取消要求の応答と元SQLの結果を個別に確認します。

旧圧縮、パッケージ、配列、ストリーム取得、出力markerのLOB locator、mixed CLOBの任意位置書き込みは対象外です。ログ付き実表の行の復元と実ホストでのSQL中断は未確認です。

## ローカル検証

Linuxで、リポジトリのルートから実行します。

```sh
cargo build -p ts5250-hostserver --features client --examples --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
```

WindowsはWindows用にビルドし、WindowsのPythonから起動します。

```powershell
cargo build -p ts5250-hostserver --features client --examples --locked
.\target\debug\examples\hostserver_database_probe.exe --self-check
py -3 -I scripts\tests\test_hostserver_database_live.py
py -3 -I scripts\tests\test_hostserver_database_probe.py .\target\debug\examples\hostserver_database_probe.exe
```

`--self-check` は固定シナリオの入力準備を行い、`network=false` を返します。合成TCP試験は同じOSのコンパイル済み実行ファイルを使い、ローカルの合成ホストとの接続、確認応答、部分失敗を検証します。実ホストは次の手順で別に確認します。

## 実ホスト検証

環境変数を渡すプロバイダーに `VERIFY_HOST`、`VERIFY_USER`、`VERIFY_PASSWORD` を設定します。必要に応じて `VERIFY_FACTOR`、取消の制御接続用には `VERIFY_CONTROL_FACTOR` を個別に渡します。`--env-prefix` で接頭辞を選べます。Pythonは指定した変数だけを読み、環境ファイルを自動探索しません。

```sh
python3 -I scripts/hostserver-database-live.py \
  --binary target/debug/examples/hostserver_database_probe \
  --scenario read_only --security plaintext --repeat 2
```

```powershell
py -3 -I scripts\hostserver-database-live.py `
  --binary .\target\debug\examples\hostserver_database_probe.exe `
  --scenario read_only --security plaintext --repeat 2
```

TLS接続では `--security tls` と信頼するDER形式のCA証明書を `--ca-der <path>` で指定します。必要なら `--signon-port` と `--database-port` を明示します。`--repeat` は1～8回、既定は2回です。期限は子全体の `--deadline-ms`、接続準備の `--bootstrap-timeout-ms`、SQL操作の `--operation-timeout-ms` で指定します。途中で失敗した時点で後続試行を止め、別接続からの後片付けは行いません。

| シナリオ | 固定の検証内容 |
|---|---|
| `read_only` | 準備済み整数markerの再利用、NULL・負の小数・文字、結果の終端と解放 |
| `lob` | BLOBと単一バイトCLOBの分割読み取り、入力locatorの上書き・切り詰め・bind・解放 |
| `transaction` | 作成応答を確認した会話の固定QTEMP一時表で件数、commit、rollback、設定変更、DROP、不在確認 |
| `cancel` | 固定の待機処理に別途認証した制御接続で取消を要求し、応答、元のSQLの結果、両接続の終了を観測 |
| `workflow` | 有界 CSV 取込、固定 QTEMP 一時表へのパラメータ付きバッチ INSERT、順序バッチ、部分完了（確定件数と不確定範囲の分離）、期限超過、後片付けを確認 |
| `plan` | `QSYS2.DUMP_PLAN_CACHE_TOPN` による QTEMP 採取、モニター記録の要約・詳細構築、`-443/38501` 権限不足分類、部分完了・期限超過、QTEMP 後片付けを確認 |

任意のSQL、表名、対象ジョブ、IFSパスを受ける引数はありません。入力は1 MiB、出力は64 KiBで、出力は完全なJSONと終了コードが一致したときに受理します。発行するのはシナリオ、確認件数、状態と閉じた失敗分類です。資格情報、SQL本文、結果値、診断本文、識別子は出力しません。一時表の作成や後片付けを確認できなければ不明として扱います。取消応答はホストが要求を受け付けたことを示します。実際の中断は元SQLの結果で確認します。

一時表のシナリオでは、同一の会話で作った固定テスト行のrollback後の件数を `rows_after_rollback` に記録します。観測した1行または2行を使って次のinsert後を検証します。作成の応答を分類できない場合は会話を閉じ、後続操作や反復を中止します。

Source版とLinux・Windowsネイティブ版での実ホスト比較は統合工程で記録します。通常検証にはPython標準ライブラリーを使います。アプリの起動にはRust製のバイナリを使います。
