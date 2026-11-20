# 調査 — ネイティブアプリケーションの利用者と所有権

## F1。現在のRustサーバー

`crates/server/src/lib.rs` の `RunningServer::start_cancellable` は、静的資産を検証してからloopbackへbindする。保存先が指定されたときは設定ストアをローカル方式で開く。HTTPの状態は起動時の資産スナップショットと別の `terminal::Terminal`。設定を解決するHTTP入口や認証Cookieはまだ結線されていない。設定ストアを単独で使う起動試験と異常系には既にLinux／Windowsの資産がある。

`terminal/mod.rs` の `Slot` は1接続、`same_origin` はHostの完全一致と、書込みでOriginの完全一致を要求する。16バイト乱数のハンドルと公開画面の版を区別し、古い版の入力を拒否する。接続待ちとホストI/Oはスロットロックの外。起動時に開いたストアと端末の所有者は現在別経路にある。親T13では、HTTPから作る身元と設定解決、端末を同じ所有判断につなぐ必要がある。

## F2。設定と秘密の所有元

`settings/access.rs` の `Authentication::authorize` がローカル／認証付きを区別し、共有・ローカル個人・利用者所有の各範囲を閉じる。`settings/store.rs` の `configuration` と `resolve_session` は受け取った `Actor` と `Scope` を必須にする。セッションが参照するシステムは同一範囲。共有の資格情報は別の型と保存欄で、`has_shared_credential` が有無を返し、`resolve_shared_credential` は許可された接続側だけへ復号を渡せる。共有のプリンター設定も別の関数で受理する。

`settings/disk.rs` は状態ディレクトリの所有ロックを一つ保持する。Windowsのreparse point、Unixのディレクトリ権限とリンクを確認し、長さを制限して読み、一時ファイルへの書込みと同期後に置換する。ディレクトリ同期のみ未確認の場合は既に置換済みと分類する。この同じディレクトリに独立したアカウント文書を加えれば、ロック、読み込み上限、失敗原子性を再利用できる。

## F3。移行元の利用者操作

`packages/server/src/auth.ts` の `UserStore` と `SessionStore`、`registerAuthRoutes`、`admin.ts` の各操作を確認した。ブラウザーは期限付きCookie、外部クライアントはBearerを使う。APIトークンは一度返し、保存値はダイジェスト。利用者管理は管理者専用。設定の保存側で所有権を検査する根拠は `config-store.ts` の `assertAccess` と `AGENTS.md` のアカウント規約。移行元のハッシュ形式、Cookie名、保存資料、URLと後方互換処理の採用は前提にしない。生の資格情報や実機の画面は採取していない。

## F4。権限とI/Oの順序

`crates/tn5250/src/session/client.rs` の `DisplaySession` は接続と状態を別workerに保持する。`submit` は受信キューに最大1件を置き、その結果は `PendingCommand` から返る。`close` は停止を知らせてworkerの終了を待つ。従ってHTTPで受け付けた直後を送信済みとはみなせない。起動中の接続は公開前に認可を再確認する。キューに置く手前の権限確認、処理中の待機上限、撤回で新規処理を止める時点、結果を返す時の再確認をサーバーが持つ。送達判定は既存端末ライブラリの型に委ねる。

## F5。採用に関係する一次資料

Argon2idはアカウント用パスワードのKDF。RustCryptoの実装はRustで、既存 `ring` は乱数とトークンダイジェストを提供できる。固定したKDFのパラメータ、入力長、同時実行枠を設計し、アカウント未知時にも同じKDFで判定する。環境に依存する時間値はLinux／Windowsで測る。 [RFC 9106](https://www.rfc-editor.org/rfc/rfc9106.html) [RustCrypto Argon2](https://docs.rs/argon2/0.5.3/argon2/) [OWASP Password Storage](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html)

Hostは対象HTTP authority、Originはブラウザー境界を識別する。両方の重複と値をサーバーで検査する。Cookieの発行とBearerの解析は別入口。HTTPは今回ループバックとし、外部に公開する場合の安全な配信は後続の統合で扱う。 [RFC 9110](https://www.rfc-editor.org/rfc/rfc9110.html#section-7.2) [WHATWG Fetch](https://fetch.spec.whatwg.org/#origin-header) [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750.html)

後続のVS Code clientは、公式の `browser` エントリとブラウザー通信を利用できる。MCPのstdioはstdoutがプロトコル専用で、Streamable HTTPは同じ公開権限を必要とする。このworkはこれらへ共通の権限値を渡せるようにする。 [VS Code Web Extensions](https://code.visualstudio.com/api/extension-guides/web-extensions) [MCP Transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)

## 設計に残す項目

- アカウント文書の新規作成入口、最後の管理者の不変条件、失効時に取り消せる範囲と永続後の公開順序。
- 設定の既存 `Scope` とHTTPの指定、原子的更新の競合、保存先が入らないローカル運転の結果。
- 端末の起動・公開・入力・切断を所有者に分ける方法、認証失効と保留操作の上限。
- CookieとパスワードJSON、Bearer、旧来のローカル直接接続、TLS信頼元の設定の役割。
- 実機アカウント変更は不要。新規ローカルアカウントと合成TCP対向で認可と通信開始を別々に判定する。
