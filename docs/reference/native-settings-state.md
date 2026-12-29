# 新規利用者向けの設定・秘密・状態保存

単独サーバーおよびTauriは、`--state-dir` が指すローカルの保存領域を使います。デスクトップではTauri内のサーバーが同じ保存領域を所有します。`--state-dir` を省いた通常起動ではOS標準の既定保存先（Linux: `$XDG_DATA_HOME/rs5250` または `$HOME/.local/share/rs5250`、macOS: `~/Library/Application Support/rs5250`、Windows: `%LOCALAPPDATA%\rs5250`）を自動的に使います（`rs5250-desktop --smoke-test` のみ省略）。保存先は自分のOSアカウントが管理し、配信する静的資産のディレクトリーから外してください。

## 起動

Linuxの例です。親ディレクトリーには利用者が管理する既存のディレクトリーを指定してください。

```sh
cargo run -p ts5250-server -- --web-root ui/dist --state-dir "$HOME/.rs5250"
cargo run -p ts5250-desktop -- --web-root ui/dist --state-dir "$HOME/.rs5250"
```

WindowsのPowerShellの例です。

```powershell
cargo run -p ts5250-server -- --web-root ui/dist --state-dir (Join-Path $env:LOCALAPPDATA 'rs5250')
cargo run -p ts5250-desktop -- --web-root ui/dist --state-dir (Join-Path $env:LOCALAPPDATA 'rs5250')
```

同じ保存先で同時に実行できるのは1インスタンスです。先に起動したインスタンスが閉じると再度開けます。固定の `settings.lock` は残るため、稼働の判定には実際のロックを使います。Linuxでは新しく作るディレクトリーに本人用の権限を設定し、広いアクセス権を持つ保存先は拒否します。Windowsでは保存先が親から継承するACLに従うため、利用者のアプリデータ領域を使います。

## 鍵と共有の信頼設定

暗号化に使う鍵は64桁の16進数で、起動プロセスへ `TS5250_STATE_KEY` として明示的に渡します。同じ保存先を次回開く際も同じ鍵を使用します。鍵は暗号文と一緒に保存せず、鍵保管先は運用者が選びます。鍵を指定せずに非秘密の設定とメタデータを利用できます。暗号化する資格情報・マクロの新規保存と復号には鍵が必要です。鍵の形式不正または保存中の鍵との不一致は起動時に分類して拒否します。

資格情報とマクロの内容はAES-256-GCMで保管し、用途と対象IDに結び付けます。マクロでは所有者も認証します。共有の資格情報は、運用側が明示した環境変数参照も使用できます。別の仕組みから利用する場合、権限を検査した後、入力された変数名を明示的に解決するサーバー側の処理を渡します。

## 保存する値と状態

| 文書 | 内容 |
|---|---|
| `server-settings.json` | 共有のシステムとセッション、接続資格情報、プリンター方針 |
| `personal-settings.json` | 個人が所有するシステムとセッション |
| `personal-state.json` | 個人の表示設定と暗号化したマクロ |

新規形式の文書バージョンは1です。文書が未作成の場合は空として開きます。破損、未知バージョン、存在しない親への参照は拒否するため、既存の内容を保ったまま原因を確認できます。保存は同じディレクトリー内で同期した一時ファイルを置換します。呼び出し元は `CommitStatus` から置換後にディレクトリー同期を確認できたかを取得できます。Windowsの電源断直後のディスク状態は未検証です。

`ts5250_server::settings::SettingsStore` は認証モードと呼び出しのアクターを検査します。ローカル起動は単一利用者のモードです。認証するサーバーでは認証済みのIDからアクターを確定して渡します。一般ユーザーは本人の個人領域だけを扱い、共有の信頼設定にアクセスできるのは管理者です。HTTP・MCP・設定画面への公開は移行全体T13で接続します。

通常の起動検証は、Node.jsを外したPATH、試験用の保存先、合成データを使います。Linuxでは `python3 scripts/native-smoke.py`、Windowsでは `scripts/windows-smoke.ps1` で実行ファイルから保存先を開くことを確認できます。
