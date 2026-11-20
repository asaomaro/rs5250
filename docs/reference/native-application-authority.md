# ネイティブサーバーの認証と設定

Rust サーバーと Tauri デスクトップは同じ設定を使います。既定では `127.0.0.1` で単一利用者として動作し、5250 端末へホストを直接指定できます。`--accounts` を指定すると、サインイン後に自分に許可された保存済み接続先を選択できます。

## 起動

### Linux

```bash
IFS= read -r -s -p '管理者パスワード: ' ts5250_password
printf '\n'
printf '%s\n' "$ts5250_password" |
  ./target/debug/ts5250-server account-init --state-dir ./state --user admin
unset ts5250_password

./target/debug/ts5250-desktop --web-root ./web --state-dir ./state --accounts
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

.\target\debug\ts5250-desktop.exe --web-root .\web --state-dir $state --accounts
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
| 保存済みの 5250 端末への接続と一覧 | `/api/terminals` の `GET` と `POST` | ローカル、許可された利用者 |
| 端末の表示、入力、切断 | `GET /api/terminals/<handle>`、`POST /api/terminals/<handle>/input`、`DELETE /api/terminals/<handle>` | 作成した利用者、管理者。作成元の資格情報が有効な接続 |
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

保存済み接続の初期対象は 5250 ディスプレイです。デスクトップの設定選択は個人設定と許可された共有設定を表示します。

## 固定対向での確認

Rust のネイティブビルドを行い、単体サーバーの起動・再起動・設定保存と、WebView から行うサインイン・端末入力・ログアウトを確認します。試験は一時ディレクトリの合成資格情報とループバックの固定対向を使います。

Linux では Xvfb と WebKitGTK を利用します。

```bash
cargo build --locked -p ts5250-server -p ts5250-desktop
python3 -I scripts/native-authority-smoke.py
python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop \
  --account-server target/debug/ts5250-server
```

Windows では x64 MSVC の開発環境、WebView2 と Python の `websocket-client` を利用します。

```powershell
cargo build --locked -p ts5250-server -p ts5250-desktop
python -I scripts/native-authority-smoke.py --binary .\target\debug\ts5250-server.exe
python scripts/terminal-webview-smoke.py --binary .\target\debug\ts5250-desktop.exe --account-server .\target\debug\ts5250-server.exe
```
