# ネイティブサーバーの認証と設定

Rust サーバーと Tauri デスクトップは同じ設定を使います。既定では `127.0.0.1` で単一利用者として動作し、5250端末へホストを直接指定できます。保存済み接続先では5250端末、TN3270、VTを選べます。`--accounts` を指定すると、サインイン後に自分に許可された保存済み接続先を選択できます。

## 起動

### Linux

```bash
IFS= read -r -s -p '管理者パスワード: ' ts5250_password
printf '\n'
printf '%s\n' "$ts5250_password" |
  ./target/debug/ts5250-server account-init --state-dir ./state --user admin
unset ts5250_password

./target/debug/ts5250-desktop --web-root ./ui/dist --state-dir ./state --accounts
```

### Windows PowerShell

状態の保存先には、起動する Windows 利用者とシステム管理主体が読み書きできる専用ディレクトリを指定します。例では利用者プロファイルの ACL を継承します。

```powershell
$state = Join-Path $env:LOCALAPPDATA 'ts5250-state'
& {
  $OutputEncoding = [Text.UTF8Encoding]::new($false)
  $secret = Read-Host '管理者パスワード' -AsSecureString
  try {
    [Net.NetworkCredential]::new('', $secret).Password |
      .\target\debug\ts5250-server.exe account-init --state-dir $state --user admin
  } finally {
    $secret.Dispose()
  }
}

.\target\debug\ts5250-desktop.exe --web-root .\ui\dist --state-dir $state --accounts
```

ブラウザー単独で使う場合はデスクトップの代わりに `ts5250-server` を同じ引数で起動し、標準エラーに表示される待受け URL を開きます。`--port` でポートを固定できます。状態ディレクトリは Web 資産の外に置きます。初期化は既存のアカウント文書がある場合に拒否されます。パスワードは15文字以上かつ UTF-8 で1,024バイト以下です。

## アクセスと接続の API

| 操作 | 経路 | 使える利用者 |
| --- | --- | --- |
| 利用方式と現在の身元 | `GET /api/access` | 全員 |
| サインイン、Cookie のログアウト | `POST /api/access/sessions` と `DELETE /api/access/sessions/current` | 認証付き起動 |
| 自分の設定の取得と一括保存 | `GET /api/settings` と `PUT /api/settings` | ローカル、ログイン済み利用者 |
| 共有設定、他の利用者の設定 | `/api/settings?scope=shared` と `/api/settings?owner=<id>` | 共有はローカルまたは管理者、他者の設定は管理者 |
| ホスト資格情報の設定と有無の確認 | `/api/settings/credentials/<system>` の `GET`、`PUT`、`DELETE` | ローカル、管理者 |
| プリンターポリシーの設定と参照 | `/api/settings/printer-policy/<session>` の `GET`、`PUT`、`DELETE` | ローカル、管理者 |
| 保存済み端末への接続と一覧 | `/api/terminals` の `GET` と `POST` | ローカル、許可された利用者 |
| 端末の表示、入力、切断 | `GET /api/terminals/<handle>`、`POST /api/terminals/<handle>/input`、`DELETE /api/terminals/<handle>` | 作成した利用者、管理者。作成元の資格情報が有効な接続 |
| 5250端末の関連プリンター | `GET /api/terminals/<handle>/printer` | 取得済み表示の作成元の資格情報でアクセスし、両回線の作成元が有効な利用者 |
| 保存済みプリンターへの接続と一覧 | `GET /api/printers`、`POST /api/printers` | ローカル、許可された利用者 |
| プリンターの帳票一覧と切断 | `GET /api/printers/<handle>`、`DELETE /api/printers/<handle>` | 作成した利用者、管理者。作成元の資格情報が有効な接続 |
| 帳票の閲覧、取得、出力判断 | `GET /api/printers/<handle>/jobs/<job>/preview`、`GET /api/printers/<handle>/jobs/<job>/file`、`POST /api/printers/<handle>/jobs/<job>/decision` | 同じ接続で利用が許可された利用者 |
| アカウントの参照と変更、Bearer の発行・失効 | `/api/accounts` と `/<id>`、`/<id>/role`、`/<id>/password`、`/<id>/bearer` | 管理者 |

サインイン本文は `id` と `password` です。管理者はアカウント作成時に `role` も指定します。登録できる役割は `administrator` と `user` です。接続作成本文は `{"session":"display"}` です。共有設定から接続する場合は `"selection":{"scope":"shared"}` を加えます。

接続作成後は、返された `handle` で10秒以内に最初の `GET /api/terminals/<handle>` を送ります。最初の表示要求が届かなかった接続はこの時間で回収します。

保存時は `GET /api/settings` が返す `version` と編集した `configuration` を一緒に `PUT` します。設定には `systems` と `sessions` があり、セッションの `system` は同じ保存範囲のシステムを参照します。公開版が古い場合は409になります。個人設定などが残っている利用者IDは、アカウントを削除した後も再登録が拒否されます。

| 条件 | 形式 |
| --- | --- |
| 保存したホスト資格情報 | `{"kind":"password","password":"…"}` |
| 起動環境から供給するホスト資格情報 | `{"kind":"environment","provider":"変数名"}` |
| 保存した端末の TLS | システムの `endpoint.security` を `tls` に設定し、起動時に `--host-ca-der <file>` で専用のDER証明書を指定 |

ホスト資格情報の暗号化保存には32バイトの鍵を16進数で `TS5250_STATE_KEY` に設定します。APIは資格情報の有無を返します。Bearer の値を取得できるのは発行操作の応答です。ブラウザーの書込は同一 Origin を要求し、有効な Bearer を単独で送る自動化要求は Origin を省略できます。

認証付きの待受けはローカルに限定しています。Cookie の名前には待受けポートが入り、同じ実装を複数起動しても名前の衝突を避けられます。ブラウザーは同じホスト名の別ポートにも Cookie を送るため、運用の信頼境界は同じローカル環境です。 [RFC 6265 §8.5](https://www.rfc-editor.org/rfc/rfc6265.html#section-8.5)

## 保存する端末設定

ブラウザーとデスクトップの接続先一覧に、個人設定と許可された共有設定が表示されます。システムごとにホスト、ポート、平文またはTLSを指定します。

| `sessions[].kind` | 端末 | `display_options` |
| --- | --- | --- |
| `display` | 5250端末 | 省略可。関連プリンターを設定する場合は `protocol: "tn5250"` と `associated_printer` |
| `tn3270` | TN3270 | `protocol: "tn3270"`、モデル `2`〜`5`、`host_profile: "generic"` または `"ibm_i"` |
| `vt` | VT | `protocol: "vt"`、`rows`、`columns`、`encoding: "utf8"`、`"shift_jis"` または `"euc_jp"`、`host_profile: "generic"` または `"ibm_i"` |

TN3270の既定はモデル2、CCSID 37です。入力欄はTabとShift+Tabで移動し、EnterとF1〜F24でAIDを送信します。VTの既定は24行80列、UTF-8です。VT画面の行・列を入力して適用すると、接続先がウィンドウサイズ通知を受諾している場合に新しい寸法を送ります。VTのIBM iプロファイルではCCSIDと装置名をTelnet環境に使い、入力の送信間隔を20ミリ秒にします。

入力APIは画面の `view.version` と操作を送ります。VTの文字、キー、貼り付けは `view.input_version` を使用します。この版は通常の画面更新で保持され、入力方法や端末寸法の変更で失効します。位置に依存する操作とVTの寸法変更には画面版を使用します。結果の `aid` が `flushed` の場合はローカルの送信が完了しています。`unknown` の場合はホストの状態を確認してから次の操作を判断してください。

保存端末は全体で32接続、利用者ごとに4接続を同時に利用できます。各端末で同時に実行できる入力は1件です。利用中の枠が埋まると `BUSY` を返します。

## 5250プリンター

保存設定で `kind` を `printer` にします。`ccsid` を省略すると37を使用します。`device` にホストが割り当てた装置名を指定できます。ホスト変換を利用する場合は `printer_options.transform_to` に `*HP4` のようなモデル識別子を渡します。TLSを使う場合は端末接続と同様に `--host-ca-der` を指定します。

接続先一覧でプリンターを開き、帳票を選びます。SCSはその場でプレビュー、ファイル取得と印刷ができます。ホスト変換済み帳票は元のバイト列を `.prn` ファイルとして取得できます。全体で8接続、利用者ごとに2接続を同時に利用できます。接続ごとに直近4件かつ最大8 MiBを保持し、回収件数を表示します。

`printer_options.output_mode` は既定の `capture` または `confirm` を指定します。`confirm` では帳票の終了応答を最大120秒待ちます。ファイルの取得や印刷画面の操作は帳票の出力判断と独立しています。出力後は「出力済みとして応答」、破棄する場合は「帳票を破棄して応答」を選びます。APIを直接使う場合は `decision` に `written` または `cancel` を送ります。通信結果の `flushed` はクライアントから応答を書き出せたことを表します。結果不明を表示した場合はホストの状態を確認してください。

APIから独立したプリンターへ接続する場合は `POST /api/printers` に `{"session":"printer"}` のように保存済み設定のIDを渡し、返された `handle` を使って10秒以内に最初のGETを送ります。

### 5250端末からの関連付け

保存済みの表示設定 `display_options.associated_printer` には、以下のいずれかを指定できます。

| 方式 | 設定例 | 接続時の動作 |
| --- | --- | --- |
| ホスト上の装置を指定 | `{"kind":"device","name":"PRINT01"}` | 5250端末がこの装置名をホストに伝えます |
| 保存済みのプリンターを指定 | `{"kind":"session","session":"reports"}` | プリンターの回線を用意し、ホストが確定した装置名を受け取ってから5250端末を接続します |

装置名はASCII大文字、数字、`#`、`$`、`_`、`@` の1〜10文字です。保存済みプリンターは表示と同じ保存範囲に置き、同じホストを指定します。ポートとTLSは回線ごとに設定できます。保存済みプリンター方式で関連が成立するとツールバーに「関連帳票」が現れます。「端末に戻る」で最新の画面と入力フォーカスに戻ります。

関連先のAPIは `state` に `none`、`device`、`connecting`、`unavailable`、`ready` のいずれかを返します。`ready` の応答に含む `handle` と `label` を使って、通常のプリンターAPIから帳票を参照できます。関連付けが作成した回線は、この取得後に同じ資格情報の一覧へ表示され、帳票の取得・操作にもその資格情報を使います。同じ設定版と作成元の資格情報で回線を共有し、最後の表示終了時に解放します。先に手動で開いたプリンターは通常の認可で管理できます。

自動PDFとOSプリンターへの自動出力は別工程で扱います。

## 固定対向での確認

Rust のネイティブビルドを行い、単体サーバーの起動・再起動・設定保存と、WebView から行うサインイン・端末入力・ログアウトを確認します。試験は一時ディレクトリの合成資格情報とループバックの固定対向を使います。

LinuxではXvfbとWebKitGTKを利用します。VTのクリップボード試験には、隔離したX11画面で `xclip` を使用します。

```bash
cargo build --locked -p ts5250-server -p ts5250-desktop
python3 -I scripts/native-authority-smoke.py
python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop \
  --account-server target/debug/ts5250-server
python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop \
  --account-server target/debug/ts5250-server --multiprotocol
python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop \
  --account-server target/debug/ts5250-server --printer --printer-io
python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop \
  --account-server target/debug/ts5250-server --associated-printer
```

Windowsではx64 MSVCの開発環境、WebView2、Pythonの `websocket-client` を使います。システムの印刷画面まで検証する場合は通常のデスクトップを表示します。ファイル取得までを検証する場合は `--printer-download-only` を使います。貼り付けはWebView2内の合成イベントで検証します。WindowsのOSクリップボードと日本語IMEの実操作は未確認です。

```powershell
cargo build --locked -p ts5250-server -p ts5250-desktop
python -I scripts/native-authority-smoke.py --binary .\target\debug\ts5250-server.exe
python scripts/terminal-webview-smoke.py --binary .\target\debug\ts5250-desktop.exe --account-server .\target\debug\ts5250-server.exe
python scripts/terminal-webview-smoke.py --binary .\target\debug\ts5250-desktop.exe --account-server .\target\debug\ts5250-server.exe --multiprotocol
python scripts/terminal-webview-smoke.py --binary .\target\debug\ts5250-desktop.exe --account-server .\target\debug\ts5250-server.exe --printer --printer-io
python scripts/terminal-webview-smoke.py --binary .\target\debug\ts5250-desktop.exe --account-server .\target\debug\ts5250-server.exe --associated-printer
```

関連帳票の試験は、表示とプリンターの二つの固定対向で `IBMASSOCPRT` の値、帳票の表示、端末への復帰と実際の入力、ログアウト時の消去と両回線の解放を確認します。Windowsでは表示入力のHTTP応答を保留するケースも試験します。関連付けによる実機プリンターの動作は専用装置での確認が必要です。

## 匿名初期画面の実機確認

確認を許可された接続先を起動環境の `PUB400_HOST` に設定します。プローブは一時的なローカル設定からポート23へ平文で接続し、TN3270とVTの匿名の初期画面を各2回確認して切断します。ユーザー名、パスワード、操作キーは送信しません。一時設定は実行後に破棄し、標準出力は条件の成否とOS、プロトコル、試行番号だけを返します。

```bash
python3 -I scripts/native-multiprotocol-live.py --binary target/debug/ts5250-server
```

```powershell
python -I scripts/native-multiprotocol-live.py --binary .\target\debug\ts5250-server.exe
```
