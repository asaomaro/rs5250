# IBM i IFSのネイティブ操作

`ts5250-hostserver` の `client` featureを使います。`Client::connect` で認証した `Service::File` 接続を `IfsClient::open` に渡します。同じ接続の交渉結果は `metadata()` で取得でき、操作を終えたら `close()` でローカル接続を閉じます。

| 入口 | 確認できる内容 |
|---|---|
| `stat`、`list_directory` | 単一パスの属性、一覧の確定ページ、同じカーソルでの続きや末尾 |
| `read_file` | 受理したバイトの接頭範囲、EOFまたは指定範囲の完了、途中失敗、ハンドル閉鎖 |
| `read_text_file` | 同じハンドルの内容CCSIDと、生のバイトに対する厳密な文字変換の結果 |
| `create_file`、`write_file`、`write_text_file` | 新規作成・既存範囲の更新・明示置換と、開設の受理、確認済み書込量、閉鎖 |
| `create_directory`、`delete_file`、`remove_directory`、`rename` | 対象への一回の操作と肯定・拒否・未送信・結果不明 |

`IfsPath` は個々の対象を指す絶対パスを表します。一覧だけが内部で選択パターンと再開値を使います。一覧の上限は1ページ63行、16ページ、累積8 MiBです。`DirectoryCursor` は元の接続を借用します。

バイト読み取りの既定上限は本文16 MiB、1要求32 KiB、4096要求、送受信累積32 MiBです。`IfsReadOptions` で下げられます。EOF、範囲完了、ローカル上限、確定済みの本文、ハンドル閉鎖は別々に取得できます。文字読み取りはストリームの先頭からEOFまで取得した本文が対象です。`IfsTextOptions` の明示CCSIDまたは確認済みの内容タグを使います。文字出力にも別の上限があり、変換に失敗したときも受理済みのバイトを参照できます。 文字変換の判定まで操作の絶対期限を使います。変換が期限を超えた場合は確認済みの本文・EOF・閉鎖結果を返し、接続を退役させます。

`IfsWriteOptions` のモードは `CreateNew`、`UpdateExisting { offset }`、`ReplaceExisting` です。書込範囲、全文の符号化、各予算はOPEN前に検査します。新規・置換の文字書込は指定したCCSIDをOPENへ渡します。既存ファイルの範囲更新では本文の符号化に使います。結果はOPENの状態、確認済みの書込量、ハンドルの閉鎖を返します。改名は既定で既存の宛先を保護し、`rename_with_policy` の `IfsRenamePolicy::Replace` でだけ置換を指定できます。

## 読み取り専用の実機確認

本人が管理する検証用ファイルを `VERIFY_IFS_FIXTURE` に指定します。値は認証プロフィールのホーム内の `ディレクトリー名/ファイル名` 形式です。各名前は1〜64文字のASCII英数字とピリオド・ハイフン・アンダースコアです。ファイルの符号化は `VERIFY_IFS_CCSID` に数値で指定します。事前にACS等でホーム・親とファイルの所有者を確認し、通常ファイルでリンクがなく、内容タグがパス用CCSIDと異なる1〜4096バイトの検証用データを選びます。接続情報は [Programの別プロセスハーネス](native-hostserver-program.md#node不要の別process-harness) と同じ明示環境プロバイダーから渡します。

```sh
cargo build -p ts5250-hostserver --features client --examples --offline --locked
cargo test -p ts5250-hostserver --features client --all-targets --offline --locked
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/hostserver-program-live.py \
  --binary target/debug/examples/hostserver_program_probe --scenario ifs \
  --security plaintext --env-prefix VERIFY --repeat 2
```

WindowsではWindowsネイティブのexeとPythonを使います。

```powershell
py -3 -I scripts\hostserver-program-live.py --binary .\target\debug\examples\hostserver_program_probe.exe --scenario ifs --security plaintext --env-prefix VERIFY --repeat 2
```

`--scenario ifs` は1本の認証済みFile接続で、ホーム属性、続き付きの2ページ、不在OPEN、検証ファイルの属性と本文、内容CCSID、EOF、文字変換、ハンドルと接続の終了を確認します。失敗が発生した回で反復を止めます。レシートには確認済みの工程と固定分類だけを出力します。変更操作は固定対向で検証します。
