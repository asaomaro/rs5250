# IBM iのオブジェクト・ユーザー・ジョブ一覧

`ts5250-hostserver` の `client` featureで、認証済みの `CommandClient` から型付き一覧を利用できます。型は `ts5250_hostserver::lists` にあります。

| 入口 | 選択 | 返す項目 |
|---|---|---|
| `list_objects` | 単一名、末尾の `*` による前方一致、全件。明示ライブラリーまたはライブラリー一覧。任意の種別 | 名前、ライブラリー、種別 |
| `list_users` | プロファイル名と、全件・ユーザー・グループ・指定グループ所属・グループ無し | プロファイル、区分、メンバーの有無、説明、受信順のグループ |
| `list_jobs` | ジョブ名、ユーザー、6桁番号、種別を指定する `JobQuery::Matching`。現在の会話は `JobQuery::Current` | ジョブ名、ユーザー、番号、利用可能な状態・種別・サブタイプ |

`ListOptions::new(max_entries, page_entries)` は全体1〜4096件、1ページ1〜128件を受け付けます。既定は全体200件、1ページ128件です。現在ジョブは同じ接続で取得した完全修飾名を照合し、1件の場合にだけその行を取得します。行の情報が利用できない場合は `JobInformation::Unavailable` です。名前と説明は明示アクセサから読めます。

`ListResult` は確定した行、取得終了状況、閉鎖結果を返します。件数上限に達したときは `MaxEntries` とホストの件数を確認できます。失敗したページの行は公開されず、前に確認したページの行は残ります。ホストが接続内の一覧を閉じた応答は `ListCleanup::Acknowledged` です。開設前の失敗、拒否、不明を別々に返します。失敗を伴う返り値では `reply()` から受理済みのProgram診断を明示的に参照できます。

要求、待機、取得、閉鎖に同じ接続と一つの絶対期限を使用します。途中でfutureを破棄するとローカルの接続を手放します。以後の遠隔状態は不明です。閉鎖を確認できない接続も再利用できません。QGYのハンドルはライブラリー内部で所有します。PageとCloseの実装は後続のスプール一覧からも同じCommand内で利用できます。

## 合成試験と実機

[Program検証手順](native-hostserver-program.md) と同じ `hostserver_program_probe` を使います。開発用Pythonは同じOSのコンパイル済み子プロセスを管理します。Linuxの例を示します。接続先と資格情報は明示した環境プロバイダーから渡します。

```sh
cargo build -p ts5250-hostserver --features client --examples --offline --locked
cargo test -p ts5250-hostserver --features client --all-targets --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/hostserver-program-live.py \
  --binary target/debug/examples/hostserver_program_probe --scenario lists \
  --security plaintext --env-prefix VERIFY --repeat 2
```

Windowsは同じfeatureでビルドしたexeと、WindowsネイティブのPythonを使います。

```powershell
py -3 -I scripts\hostserver-program-live.py --binary .\target\debug\examples\hostserver_program_probe.exe --scenario lists --security plaintext --env-prefix VERIFY --repeat 2
```

実機シナリオはIBM提供の標準オブジェクト1件と同じライブラリーの先頭2ページ、認証ユーザー自身のプロファイル、同じ接続の現在ジョブ、空一覧を確認します。1ページ1件で指定し、2件が異なることを確認します。各一覧の閉鎖応答と最後のローカル終了を別々に検査します。1件でも失敗すれば後続の確認と反復を中止します。証跡は固定ステップ、件数、状態と終了分類で、ホスト名・認証情報・生データ・行の識別子・ハンドルを出しません。
