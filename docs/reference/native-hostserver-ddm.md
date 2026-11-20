# IBM i DDMの固定レコード書き込み

`ts5250-hostserver` の `client` featureを使います。`Client::connect_ddm` に資格情報とシステムCCSIDを指定した `DdmOptions` を渡します。共通サインオンで得た認証属性を使い、同じホストの専用ソケットでDDMを認証します。DDMの既定ポートは平文446、TLS 448です。`ClientConfig::with_ddm_port` で明示できます。TLSは同じ設定の信頼とホスト名検証に従います。

| 入口 | 処理 |
|---|---|
| `DdmRecordLayout::new` | 形式名と宣言順の固定列を指定する |
| `DdmRecordLayout::encode` / `raw` | 型付き値、または正確な幅の生本文とNULLの指定から行を作る |
| `DdmClient::open_member` | ライブラリー、ファイル、メンバーを明示し、ホストの幅・間隔と一致する書き込み用ハンドルを取得する |
| `DdmMember::write_one` / `write_many` | 形式を照合して順に書く。件数・幅の制限に従って分割する |
| `DdmMember::close` / `DdmClient::close` | ハンドルの閉鎖確認、または認証済みソケットのローカル終了 |

固定CHARは列ごとの対応EBCDICで変換し、置換や切り詰めを拒否します。符号付き2・4・8バイト整数、パックDECIMAL、ゾーンNUMERIC、列ごとのNULLを指定できます。形式と列の定義は呼出側が事前に取得します。

1回の書き込みは、送信・受信それぞれ4 MiBまでです。全バッチで1つの期限と受信上限を共有します。受信は1論理DSS最大1 MiB、全体で16論理DSS・64物理セグメントまでです。有効な単一のS38IOFBを受信したバッチだけを確定します。

| `DdmWriteReport` | 意味 |
|---|---|
| `confirmed_rows()` | 先頭からホスト確認済みの行数 |
| `uncertain_range()` | 送信を始めたが結果を確定できない、0始まりの半開区間。バッチの全部、一部または0件が適用された可能性がある |
| `unsent_range()` | 送信を始めていない末尾の行の半開区間 |
| `failure()` | 停止理由と送達の分類 |

送達が不明のまま停止した場合、その接続は退役します。後から同じメンバーに接続しても、前回の結果不明範囲は確定しません。呼出側でホスト上の状態を照合するまで、その範囲の再送を保留してください。

## 実機での認証とローカル終了

`VERIFY_DDM_CCSID` に接続先のシステムCCSIDを指定します。接続情報は既存の [Program検証の環境変数](native-hostserver-program.md#node不要の別process-harness) を使います。

```sh
cargo build -p ts5250-hostserver --features client --example hostserver_program_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/hostserver-program-live.py \
  --binary target/debug/examples/hostserver_program_probe --scenario ddm \
  --security plaintext --env-prefix VERIFY --repeat 2
```

WindowsではWindowsネイティブのexeとPythonを使います。

```powershell
py -3 -I scripts\hostserver-program-live.py --binary .\target\debug\examples\hostserver_program_probe.exe --scenario ddm --security plaintext --env-prefix VERIFY --repeat 2
```

必要に応じて `--signon-port` と `--ddm-port` を明示します。レシートには `ddm_authenticated` と `ddm_closed` のうち連続して確認できた工程と、停止時の固定分類だけが入ります。各反復は新規プロセスで、失敗した回で終了します。このコマンドにファイルやメンバーを渡す欄はありません。正のメンバー開閉、単件・複数件の書き込み、拒否・切断後の送達分類は合成対向で検証しています。実機の正の書き込み、閉鎖、TLSは未確認です。
