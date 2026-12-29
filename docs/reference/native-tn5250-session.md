# TN5250表示セッション

`ts5250-tn5250` の `client` featureでRustアプリから表示端末へ接続できます。`TransportConfig::prepare` で接続先・平文またはTLS・期限を指定し、`DisplaySession::connect` に `DisplayOptions` と `SessionTiming` を渡します。TLSは指定した信頼設定と接続名を検証します。

`subscribe()` の `latest()` と `changed()` は最新の画面、状態、終端を返します。描画や入力欄の参照にはマスク済みの画面を使い、その画面に付属する `DisplayVersion` と `Interaction` を `submit()` に渡します。受理された操作を同じ表示上で続ける際は `InteractionReceipt::next_version` を使えます。別表示に進んだ操作は古い世代として拒否されます。待機中のAIDの結果は、その処理による画面か終端を公開した後に届きます。AIDの `Flushed` はローカル送信の確認です。ホストでの処理は後続の表示や終端から確認します。

端末が受け取ったD9/55の定義は、マウス入力とダブルクリック間隔を通して使えます。 [TN5250のプログラマブルマウス](native-tn5250-programmable-mouse.md)

FCW 0x89の強調は公開画面の実効属性と `InputStatus::cursor_visible` に反映されます。カーソルが非表示でも、欄に入った位置から上下に移動できます。画面の全・部分復帰とSysReqの終了後にも強調と入口位置を利用できます。ホストからの0x22はエラー表示を更新し、現在の画面の版を使った `Interaction::AcknowledgeMessage` で解除できます。0x6Aと0x6Cのホスト向け画面印刷返信には罫線・選択ボタン・ポインターの表示位置が含まれます。

## 端末プロファイル

`DisplayOptions::new` は標準プロファイルを使います。窓・選択欄・スクロールバーとプログラマブルマウスを表示して操作できるクライアントは `DisplayOptions::profile` に `DisplayProfile::Enhanced` を指定できます。ホストがD9/70で問い合わせると、選択したプロファイルとCCSID、Unicode、画面寸法が返ります。画面寸法とUnicodeは個別に設定できます。接続後の操作は、ホストが選んだ画面に付いてくる版を使います。

## Tauriの5250端末

Tauriの「5250端末」でホスト、平文ポート、CCSID、画面サイズ、端末プロファイルを入力して接続します。既定のポートは23です。端末内のTab・矢印・Enter・Fキーは5250の操作に使います。接続操作へ戻るにはCtrl+F6を押し、切断を選びます。

合成ホストを使う実WebView試験は、標準24×80と拡張27×132の接続、D9/70、端末のキー・クリックとホストの返信、非表示欄のマスク、切断を各2回確認します。Linuxでは試験用のXvfbを起動し、子プロセスのウィンドウへ入力します。必要に応じて `--xvfb` で実行ファイルを指定します。Windowsはネイティブ版Pythonと検証用の `websocket-client` を使います。検証が起動するTauriはNode.jsを外したPATHで実行されます。

```sh
cargo build -p ts5250-server -p ts5250-desktop --offline --locked
python3 scripts/terminal-webview-smoke.py --binary target/debug/rs5250-desktop --account-server target/debug/rs5250-server
```

WindowsではWindowsのRustでビルドした `target/debug/rs5250-desktop.exe` と `target/debug/rs5250-server.exe` を、`py -3 scripts/terminal-webview-smoke.py --binary target/debug/rs5250-desktop.exe --account-server target/debug/rs5250-server.exe` へ渡します。WebView2の検証は、試験プロセスが所有するループバックのデバッグ接続からブラウザーの入力イベントを送ります。合成の変換途中入力を非表示欄でマスクすることと、取消後に確定文字がホストへ送られないことも確認します。日本語IMEの実入力は移行台帳T5で扱います。

拡張24×80のスクロールバー描画・操作などVue WebViewのE2E検証には `scripts/vue-webview-smoke.py` を使用します。

## ネイティブ検証

```sh
cargo build -p ts5250-tn5250 --features client --examples --offline --locked
cargo test -p ts5250-tn5250 --features client --all-targets --offline --locked
cargo build -p ts5250-tn5250 --features client,printer --example replay_session_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
cargo build -p ts5250-server --example display_session_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn5250_session_live.py
```

Windowsでは同じCargoコマンドをWindowsのツールチェーンで実行し、`target/debug/examples/display_session_probe.exe` をWindows版Pythonから起動します。

実機確認は、許可された平文の検証先を環境プロバイダーから渡して明示的に実行します。既定の接頭辞は `VERIFY` です。匿名シナリオは `VERIFY_HOST` だけを使用し、認証シナリオは `VERIFY_USER` と `VERIFY_PASSWORD` も使用します。ポートの既定は23です。

```sh
python3 -I scripts/tn5250-session-live.py --binary target/debug/examples/display_session_probe --scenario anonymous --repeat 2
python3 -I scripts/tn5250-session-live.py --binary target/debug/examples/display_session_probe --scenario seeded_signon --password-level 3 --repeat 1
```

`anonymous` は標準の英語サインオン欄を表示して閉じます。`seeded_signon` は接続先のパスワードレベルを明示し、その接続のチャレンジから代替パスワードを計算します。メインメニューを確認し、同じ接続のコマンド欄から `SIGNOFF` を送ります。`manual_signon` は画面からのサインオンを受け付けるホスト向けです。PUB400の実測では起動時の代替パスワード方式を使います。指定した回数の途中で失敗した場合はそこで停止します。結果は固定の状態と真偽値で記録します。TLSはローカルの合成対向試験で検証します。
