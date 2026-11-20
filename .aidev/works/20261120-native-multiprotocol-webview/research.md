# 調査 — TN3270とVTのネイティブWebView接続

## 調査の問い

- 新しい2端末へ設定・認可・入出力を結ぶときの再利用先と、非同期I/Oで取り消し可能な境界を特定する。
- 配布ACSで再確認できる画面・入力の事実、旧版のUIにあった操作、固定対向と実機の検証範囲を特定する。

## 判明した事実

- F1。配布物の `acsbundle.jar` 内の `plugins/emulator/acshod2.jar` を索引し、CFRで展開した `ECLSession::loadPS`、`DS3270::process3270DS`、`PS3270::processBackspaceKey`、共通 `Telnet::send_IAC_SB_NAWS` を確認した。通常の3270表示は `PSNVT3270` を読み込み、書込み・代替画面はデータストリームに従う。BackspaceはDBCSも考慮する編集経路へ入り、共通Telnetは相手が受諾したNAWSに列と行を通知する。VT種別は `vt.PSVT` を要求するが、配布の外側jarと内側jarを今回も検査してクラスを見つけられなかった。先行workは別途クラスロード試験も行った。 [3270の合成観測](../20261120-native-tn3270/verification/reference-screen-projection.json) [VTの配布物と独立対向](../20261120-native-vt/verification/reference-observations.json) [RFC 1073](https://datatracker.ietf.org/doc/html/rfc1073)
- F2。TN3270の `client::Connection` はネイティブ交渉中にTryを終える方式で、`View` が世代・モード・ロック・カーソルと物理セルを公開する。`screen::Screen::snapshot` は非表示欄の内容、DBCS構造、表示属性を公開前に除去する。`Aid` 送出と `FunctionKey` の保留送出は別入口で、後者は次のホストイベントでワイヤを発行し得る。3270モード成立前にアプリが文字やAIDを転送する必要は、今回の受け入れ基準にはない。 [3270先行調査](../20261120-native-tn3270/research.md) [RFC 2355](https://www.rfc-editor.org/rfc/rfc2355)
- F3。VTの `client::Connection` はTCP/TLS接続後から受信を処理し、`generation`、`Terminal::buffer`、`modes`、`Buffer::cell` が投影を供給する。`CellView` は隠蔽文字・結合文字を除去する。`send_key`、`send_text`、`send_paste` と `resize` に行・列検証、符号化、端末モード、ブラケット付き貼り付け、NAWSが既にある。`ConnectionConfig::prepare` のペーシング既定は無効で、旧版のIBM i向け設定には20msの実機由来の値がある。実機入力は今回も検証対象外で、固定対向でペーシングと送信内容を検証できる。 [VT先行調査](../20261120-native-vt/research.md)
- F4。TN3270とVTの `Connection::poll` は読み取りに続いてネイティブの自動応答を書き出す。`AsyncReadExt::read` を待つ段階では受信状態を変えない。受信を反映した後の自動応答中に外側がfutureを破棄すると、各ライブラリの `Writing`／`Write` がソケットを退役させる。遅い対向や入力との競合で通常接続も落とし得るため、一般の `poll` を入力と外側のselectで競争させる場合には境界を変更する必要がある。根拠は両 `crates/*/src/client/io.rs` の `poll`、`read_chunk`／`receive` と書込み所有者。
- F5。保存済み端末入口は `SettingsApi::resolve_display` と `Registry::start`。`RegisteredTerminal` が接続予約、作成元Grant、応答公開版、一件入力枠を管理する。`StepAdmission::start` がネイティブTN5250操作直前に要求元と作成元の両方を確認する。`Api::publish_for` が返却時にも両証明を検査する。生の直接接続はローカル専用の別入口。CAは起動オプションからサイズを絞って一度読み、現在はTN5250の `TlsTrust` にする。TN3270・VTの `TlsTrust::from_der` は独立しており同じDERから構築できる。各クライアントの `ConnectionConfig::prepare` は候補IPにTLS名を置き換えない。
- F6。既存WebViewの `terminal.js` は端末内をフォーカス領域とし、既にIME合成中のキー抑制、確定文字の重複抑止、端末外へ戻すキーを持つ。旧版の `VtPane.vue` はIME中のkeydownを抑制し確定文字を送る。貼り付けとキーを別メッセージにし、寸法変更を待ち合わせる。W3C UI EventsはIMEの確定に使うkeydownでも `isComposing` が真となるイベント列を定める。Clipboard API草案は `paste` 発火時にテキストの読み取りと通常の挿入の置換を扱う。APGはフォーカスの可視性と制御先の予測可能性を求める。 [UI Events](https://www.w3.org/TR/uievents/) [Clipboard API草案](https://www.w3.org/TR/clipboard-apis/) [WAI-ARIA APG](https://www.w3.org/WAI/ARIA/apg/practices/keyboard-interface/)
- F7。先行ネイティブクライアントにはWindows・Linux各2回の匿名初期表示と、別の固定対向がある。今回のアプリからの匿名初期表示は未確認。固定対向と実機では別の処理を確認し、実機の画面本文・資格情報は記録しない。 [3270のネイティブ試験](../20261120-native-tn3270/verification/formal-test-r2.json) [VTのネイティブ試験](../20261120-native-vt/verification/formal-test-r2.json)

## 影響範囲と実装アンカー

- A1。 `crates/server/src/settings/{model,store}.rs` の `Session`・`replace_configuration` と `application/settings.rs` の `resolve_display`・`SettingsApi::prepare`。設定CAS、スコープ、既定値を確定する起点。
- A2。 `crates/server/src/terminal/registry/{mod,runner}.rs` の `Registry::start`、`RegisteredTerminal::{enqueue,publication}`、`Runner::run`、`StepAdmission::start`。各接続の共有枠、停止、証明保持、版の起点。
- A3。 `crates/{tn3270,vt}/src/client/{mod,io}.rs` の `poll`／`read_chunk`、`send_aid`、`send_prepared`、`resize`。受動待機と有界な受信処理の境界。
- A4。 `crates/server/src/terminal/{mod,input,screen}.rs` の `Publication`、`InputCommand`、`View` と `web/assets/{terminal,terminal-screen}.js`。JSONの版、ネイティブ入力操作、公開画面と描画の起点。
- A5。 `scripts/terminal-webview-smoke.py` と先行authorityの `verification/formal-test-r2.json`。Linuxの実WebKitGTK、Windowsの実WebView2、実キーボードイベントの先行検証。

## 実現性、注意と設計への申し送り

プロトコルごとの既存ライブラリが必要な画面・編集・送信を持つ。接続待機を中断できる場所と、既に受け取った処理の完了を待つ場所を明示する。ネイティブ入出力と公開画面の間には能力と上限の差がある。3プロトコル用の設定と画面に判別子を置き、データを端末役割として構造化する。ブラウザーの端末寸法変更は確認できるサイズ操作へ結び、WebViewウィンドウの外枠だけを根拠に送信しない。匿名実機の受入結果と固定対向の入力・TLS・競合の結果を別々に検証する。
