# タスク — TN3270とVTのネイティブWebView接続

## 実装方針

ネイティブ受信と入力許可の境界を先に確定する。接続の型、共有Registry、端末固有の操作、WebViewを順に接続する。各タスクを独立に検証しローカルでコミットする。

## 作業順序と依存関係

下の依存欄に従う。接続数・寿命・許可の責務は統合した状態で検証するため、サブworkに分けない。

## リスクとテスト方針

待機と返信の競合、画面以外の入力条件更新、短い応答期限、表示の隠蔽、認可失効と本文の引渡しを固定対向で照合する。ネイティブWebViewはGTKとWebView2を使い、認証・入力・固定対向の結果を結ぶ。実機からの証拠は匿名の初期表示と正常終了に限る。

## タスク

- [x] T1: TN3270とVTのクライアントに、受信前の待機だけを割り込める入口を追加する。既存pollと受信済み返信の順序と期限を保つ。VTの送信許可、ペーシングの事前判定、確定済みNAWS状態を固定対向で検証する。
      対象: `crates/{tn3270,vt}/src/client/{mod,io}.rs` の `Connection::poll`、`crates/vt/src/telnet/mod.rs` / 根拠: research A3
      依存: なし
      AC: AC2, AC3, AC4
- [x] T2: TN3270・VTの保存設定、既定値、種別の検証、CAと型付き接続計画を作成する。設定CASと既存のネイティブTN5250設定を検証する。
      対象: `crates/server/src/settings/{model,store}.rs` の `Session`、`crates/server/src/application/settings.rs` の `resolve_display` と `crates/server/src/lib.rs` の `open_host_trust` / 根拠: research A1
      依存: なし
      AC: AC1, AC5
- [x] T3: 保存端末のRegistryで共通の枠、作成と取得、入力許可、終了と公開を扱う。既存TN5250で閉鎖・引渡し競合と本文枠を検証する。
      対象: `crates/server/src/terminal/registry/{mod,runner}.rs` の `Registry::start` と `RegisteredTerminal`、`crates/server/src/application/terminals.rs` の各ルートと公開 / 根拠: research A2
      依存: T2
      AC: AC1, AC4, AC5
- [x] T4: TN3270・VTを共通Registryに結び、公開投影、専用入力、VTの入力条件を接続する。3種混在の枠、古い版、送達と閉鎖、TLSをAPI固定対向で照合する。
      対象: `crates/server/src/terminal/registry/runner.rs` の所有ループ、`crates/server/src/terminal/{input,screen,mod}.rs` の変換と公開 / 根拠: research A2〜A4
      依存: T1, T3
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T5: 同じ接続ページで保存済み3種を選択して操作できるようにする。端末表示、フォーカス、VT入力列、表示版、入力版、IME、貼り付けと明示的な寸法操作を検証する。
      対象: `web/assets/{terminal,terminal-screen}.js` の `display`、入力と接続先一覧、連動するページとCSS / 根拠: research A4
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T6: 固定対向とLinux・WindowsのネイティブWebViewを同じ証拠に結ぶ。匿名の実機プローブ、Nodeなしの起動試験、公開利用資料、検証結果の記録先を整える。
      対象: `scripts/terminal-webview-smoke.py` と、ネイティブ実機の `crates/{tn3270,vt}/examples`、`docs/reference/native-application-authority.md` / 根拠: research A5・F7
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6

T1の検証はLinux・Windows各204件合格。両クライアントの対向で返信の完了と次回待機への割込みを、VTの固定時計で許可の時刻、遅延、未送信を照合した。LinuxのClippyも合格した。

T2の検証はLinux 73件、Windows 71件合格、Linux Clippy合格。ネイティブ設定の読戻しとCAS、異種設定・配列・不正寸法の拒否、平文とTLS信頼設定の準備をHTTPで照合した。

T3の検証はLinux 74件、Windows 72件合格、Linux Clippy合格。切断前に構築した応答を切断後に公開できないことと、本文の複製を含む最終の解放まで枠が保持されることを照合した。

T4の検証はLinux 285件、Windows 283件合格、Linux Clippy合格。固定対向で3270の代替寸法と隠蔽、AID、VTの入力版、NAWSと最大寸法、3種の混在所有者枠、TLS信頼元・ホスト名、固定の障害分類を照合した。

T5の検証は実WebKitGTKと実WebView2で各1組。保存一覧からTN3270とVTを開き、物理／WebViewのキー経由でTN3270のAID、およびVTの連続文字とF2の順序を対向で確認した。Linuxで既存TN5250の標準・拡張を各2回再確認した。起動した製品からNode.jsツールを除去した。

T6の検証は両OSで管理者・一般利用者のWebViewを各2組、匿名初期画面を各プロトコル2回。WebViewで変更前後のキャンバス幅・高さとNAWSを照合した。独立したLinuxのWebKitGTKブラウザーからも単体HTTPの保存先を操作した。
