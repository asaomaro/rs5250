# タスク — ネイティブアプリケーションの利用者と所有権

依存順に実装し、各タスクの固定対向・独立点検をローカルコミットする。LinuxとWindowsの実動作を計測する。外部の認証アカウントやホストデータは試験に使わない。

- [x] T1: アカウントのネイティブ文書、KDF、初期管理者の作成を実装する
      対象: `crates/server/Cargo.toml`、`src/settings/{accounts,disk,store}`、`src/main.rs` と初期化専用の引数、D1・D2とF2・F5。
      依存: なし
      AC: AC1, AC2, AC6
      検証: 固定KDFと秘密の有界入力、初期管理者の正負、文書の版・必須・上限、一意と最後の管理者、再初期化拒否、ロック、置換前の失敗と置換後の状態、Node.js無しの終了するCLI。
      結果: Linux 41件とWindows MSVC 40件、両OSのClippy、独立再点検が通過。Node.jsを探せないPATHでCLIを起動し、LinuxのPTYで直接入力拒否を確認した。

- [x] T2: Cookie、Bearer、権限の世代・許可と失効を実装する
      対象: `crates/server/src/authority`、`settings/accounts`、D2〜D4とF3・F4。
      依存: T1
      AC: AC2, AC3, AC4, AC6
      検証: 照合と発行の世代競合、期限と枠、未知アカウントのKDF、Cookie・Bearerの変化、既存権限の確認、撤回予定にした時点と公開の直列化、無関係な権限の生存、操作を持つ場合の待機と期限。成功・拒否・取消を固定時計で検査。
      結果: Linux 51件とWindows MSVC 50件、両OSのClippy、独立再点検が通過。

- [x] T3: サーバー起動、HTTP境界、サインインとアカウント管理を結ぶ
      対象: `crates/server/src/{application,lib.rs,arguments.rs,main.rs}`、`crates/desktop/src/main.rs`、D1〜D4。
      依存: T2
      AC: AC1, AC2, AC4, AC6
      検証: 既定ローカルと認証付き、設定漏れ、Host／Origin／重複、Cookie属性、BearerのCLI入口、4役割、管理の拒否と1回だけの発行応答、途中取消の所有、応答と失効の順序。次タスクとの間に認証付きでローカル専用の端末入口へ入れないことを検査。
      結果: Linux 60件とWindows MSVC 58件、両OSのClippy、HTTP固定対向、独立再点検が通過。

- [x] T4: 共有・個人設定、信頼設定と接続解決を公開する
      対象: `crates/server/src/application/settings`、`SettingsStore` の既存入口、D5とF2。
      依存: T3
      AC: AC3, AC4, AC5, AC6
      検証: 共有・自己・別所有者の参照と保存、版の競合と置換前の保存失敗で公開版・内容が保持されること、システムとセッションの関係、秘密とプリンター信頼設定の入力スコープ・有無投影、復号値の不露出、CA設定の有無と不正CAの拒否、変更前に失効した操作。
      結果: Linux 67件とWindows MSVC 65件、両OSのClippyと独立再点検が通過。

- [x] T5: ネイティブ端末のレジストリと認証失効を接続する
      対象: `crates/server/src/terminal`、`application`、必要な停止入口 `crates/tn5250/src/session/client.rs`、D3〜D5とF4。
      依存: T4
      AC: AC2, AC3, AC4, AC5, AC6
      検証: 認可済み設定の接続予約と抑止、複数接続、所有と公開版、画面・入力・切断、証明書失敗と平文への切替なし。固定対向で、許可取得前の失効は送信0件、処理中の失効は結果非公開、公開先行の応答は到達可能、停止確認期限超過は隔離して文書置換なし。操作する管理者が有効でも生成元資格情報の失効で操作と公開が拒否され、無関係な端末が存続すること、待機中のキャンセル、サーバー停止とローカルフォームの回帰。
      結果: Linux 742件とWindows MSVC 740件。両OSのClippy、固定対向のTLS・送信境界・端末所有、独立再点検が通過。

- [x] T6: ブラウザーとTauri WebViewのサインインと接続選択を結ぶ
      対象: `web/index.html`、`web/assets/{app.js,app.css,terminal.js}`、既存nativeサーバー、D6。
      依存: T5
      AC: AC3, AC4, AC5, AC6
      検証: 4役割の表示・ログイン・選択・接続・ログアウト。Cookieの送受信とブラウザーストレージ、各OSの実WebViewと物理入力の既存経路。一般利用者の自己端末選択・操作を通し、共有設定編集と他者端末への操作をUIとHTTPで拒否する。
      結果: LinuxとWindowsで認証付き各2反復、ローカル標準・拡張各2反復、両OSのClippyと独立再点検が通過。認証付きは各反復で管理者と一般利用者が入力し、接続中にログアウトした。

- [x] T7: 両OSの公開入口の固定対向と運用手順を検証する
      対象: `crates/server/tests`、`scripts`、`.aidev/config.yml`、`docs/reference/native-application-authority.md`、D1〜D6。
      依存: T6
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: Node.js無しのサーバー・Tauri起動と固定対向、設定とアカウントの保存、失効と送信・公開の全競合、両OSの既存起動、共有レシートの秘匿と後続T13範囲を記録。
      結果: LinuxとWindows MSVCの実standaloneをNode.js無しで反復起動し、Cookie失効、Bearerと設定の再起動・失効、版の拒否を確認した。運用と検証手順を記録し、独立再点検も通過した。

- [x] T8: 既存の両OS起動確認を新しいHTTP境界に合わせる
      対象: `scripts/native-smoke.py` と `scripts/windows-smoke.ps1`。正式試験R1の差し戻し。
      依存: T7
      AC: AC1, AC4, AC6
      検証: 正規Hostと同一Originの未対応POSTは404、Originを省略したPOSTは403。両OSの試験に同じ対向を置く。
      結果: LinuxとWindows各5つの既存起動ケースと独立点検が通過。
