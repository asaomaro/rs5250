# タスク — ネイティブ5250端末と関連プリンター

## 実装方針

既存のTelnet申告、同一版からの設定解決、両台帳の寿命、既存のプリンター画面を順に結ぶ。二つの回線を最後に単一の固定対向で検証する。関連回線、設定、表示の公開を個別に検証して、タスクごとにコミットする。

## 作業順序と依存関係

下の依存欄に従う。関連付けの成立を二つの接続で共同検証するため、別workへ分けない。

## リスクとテスト方針

設定版とGrantの競合、途中で確定しない装置名、初回GET期限、同時取得・最終解放とDELETE、先行の独立プリンター保護を固定対向で照合する。主表示を変えずに帳票を開く操作とフォーカス復帰はWebKitGTKとWebView2で確認する。

## タスク

- [x] T1: 高水準TN5250表示設定から既存の環境応答へ関連装置名を渡す。指定有無と実TCP上の `IBMASSOCPRT` の値を検証する。
      対象: `crates/tn5250/src/session/config.rs::DisplayOptions::prepare`、`crates/tn5250/tests/display_session.rs` の `open` と固定対向 / 根拠: research A1
      依存: なし
      AC: AC2, AC5
- [x] T2: ネイティブ保存設定に直接指定と関連セッション指定を加える。種別、名前、ホスト、参照、設定CAS、TLSの計画を検証する。
      対象: `crates/server/src/settings/{model,store}.rs` の `Configuration::validate` と `resolve_session`、`crates/server/src/application/settings.rs::resolve_saved` / 根拠: research A2
      依存: T1
      AC: AC1, AC2, AC3
- [x] T3: 表示所有者が同じGrant・設定版の関連プリンターを取得・共有する。実装置名待ち、未取得、最後の解放、切断、失効と容量を固定対向で検証する。
      対象: `crates/server/src/printer/mod.rs::{Registry,Entry}`、`crates/server/src/terminal/registry/{mod,runner}.rs` の開設と終了 / 根拠: research A3、A5
      依存: T2
      AC: AC2, AC3
- [x] T4: 許可された関連先をHTTPから公開し、WebViewで表示を保ったまま帳票を開けるようにする。表示キー、フォーカス復帰、本文・ハンドルの失効を検証する。
      対象: `crates/server/src/application/{terminals,printers}.rs`、`web/assets/{terminal,printer}.js`、`web/index.html` / 根拠: research A4
      依存: T3
      AC: AC3, AC4
- [x] T5: 二つの固定対向と両OSのWebViewを同じ証拠に結ぶ。直接指定、TLS、保護の失効、Nodeなしの実行、文書と実機確認範囲をまとめる。
      対象: `crates/server/tests/server.rs`、`scripts/terminal-webview-smoke.py`、`docs/reference/native-application-authority.md` / 根拠: research A5、F7
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T6: 正式レビューのコメントを反映し、関連回線の内部取得と帳票の公開を分ける。表示の作成元Grantと異なる有効な資格情報による取得・出力判断を拒否する。
      対象: `crates/server/src/printer/{mod,association}.rs`、`crates/server/src/application/terminals.rs`、`crates/server/tests/server.rs`
      依存: T5
      AC: AC3, AC4
- [x] T7: Windows実WebViewの遅延入力試験で表示の準備と入力受理を明示的に同期し、帳票切り替えの前後で入力した文字とEnter位置を照合する。
      対象: `scripts/terminal-webview-smoke.py::verify_associated`
      依存: T6
      AC: AC4
- [x] T8: 関連帳票の認可と主表示の認可をWebViewで個別に扱い、同じ利用者が別Grantになった場合も主接続を保持する。
      対象: `web/assets/terminal.js` と `scripts/terminal-webview-smoke.py::verify_associated`
      依存: T7
      AC: AC3, AC4

T1はLinuxとWindows各665件合格。実TCPのNEW-ENVIRONで装置名付き、名前だけの応答と、その後の画面成立を照合した。ネイティブ設定の配線を故意に外すと同じ固定対向試験が失敗した。Linux Clippy合格。

T2はLinux 90件、Windows 88件合格。設定CAS、範囲・種別・ホスト境界、同じホストの独立TLS設定と信頼がない場合の拒否、直接指定の実ワイヤを確認した。Linux Clippy合格。

T3はサーバーとTN5250を合わせてLinux 762件、Windows 760件合格。Linux Clippy合格。装置名確定とワイヤ申告の順序、共有中の切断、独立接続の保持、設定版・Grantの分離、枠と回線の返却を固定対向で確認した。独立点検の4件は修正と回帰試験を実施し、内容を `review.md` に記録した。

T4はサーバー回帰試験Linux 97件、Windows 95件とLinux Clippyが合格。両OSの実WebViewをNode.jsなしで各2回起動し、プレビュー、端末の入力フォーカス復帰、Enterの実ワイヤ、プレビュー表示中のログアウトによる本文・取得先の消去と2本の回線解放を確認した。Windowsでは実際の入力HTTP応答を保留する回帰も合格した。

T5はプリンターTLS・表示平文と、表示TLS・プリンター平文を両OSの固定対向で照合した。名前不一致と信頼元不一致を拒否し、表示TLSが失敗した場合に関連回線を解放した。OS別のWebView実測は `verification/association-webviews.json` に記録した。

T6はサーバーの回帰試験Linux 98件、Windows 96件とLinux Clippyが合格。表示の取得前と関連先の公開前の不可視、同一利用者の別Grantでの一覧・プレビュー・取得・出力判断の拒否を確認した。独立差分点検は指摘0件。

T7は画面の準備と入力応答の受理を待つ条件を追加した。Windows WebView2とLinux WebKitGTKで各2回、帳票の往復とEnter位置のワイヤ検証に合格した。独立点検は指摘0件。

T8は両OSの関連帳票回帰を各2回通した。Windows WebView2は同じ合成アカウントに別Cookieを発行し、関連帳票が消え、認証済み表示と入力フォーカスが残ることを確認した。元のCookieに戻すと再び帳票を開けた。独立点検は指摘0件。
