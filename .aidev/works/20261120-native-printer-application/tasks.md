# タスク — ネイティブ5250プリンターのアプリケーション接続

## 実装方針

既存の認可と停止の境界を使い、専用台帳、帳票本文、操作面を順に結ぶ。接続から実印刷UIまで同じ契約として共同検証するため、別workへの分割を行わず、各タスクでローカルコミットする。

## 作業順序と依存関係

下の依存欄に従う。本文・判断の公開を始める前に、接続枠と閉鎖順序を固定する。

## リスクとテスト方針

固定対向への応答と実行許可の寿命、EOF・期限・切断の競合を照合する。保持飽和、回収通知、認可と本文枠、合成SCSとHPTのバイトを個別に確認する。実WebViewで帳票の表示、取得の成立、印刷UI取消、復帰後の操作を再現する。

## タスク

- [x] T1: ネイティブの判断に実行許可を結び、保留、期限、拒否、部分送信と退役までの寿命を固定対向で照合する。
      対象: `crates/tn5250/src/printer/client.rs` の `PrinterSession::submit_decision`、`Worker::reply`、`crates/tn5250/tests/printer_session.rs` / 根拠: research A1、A6
      依存: なし
      AC: AC3, AC4
- [x] T2: プリンターの設定型、装置名、HPT、確認の上限、TLSを保存と接続計画に結ぶ。既存設定CASと共有向け信頼領域を検証する。
      対象: `crates/server/src/settings/{model,store}.rs` の `Session` と `crates/server/src/application/settings.rs` の `SettingsApi::prepare` / 根拠: research A2、A3
      依存: なし
      AC: AC1, AC3, AC4, AC6
- [x] T3: プリンターの所有台帳と接続・要約APIを作る。開始、取得、枠、ジョブ取り込み、回収通知、終了、アプリ停止と資格情報の失効を接続する。
      対象: `crates/server/src/application/{mod,printers}.rs` の `Api::drain` とプリンタールート（新規）、`crates/server/src/printer` の所有者・台帳（新規） / 根拠: research A1、A2、A6
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
- [x] T4: SCSの本文、HPTの添付と出力判断のHTTPを接続する。レンダリング・本文枠、引渡し、ジョブ境界、拒否と送達結果を固定対向で照合する。
      対象: `crates/server/src/{application/printers.rs,printer}` の要約、ジョブと本文処理（新規）、`crates/scs/src/spool_html.rs` の `render_spool_html_with_limits` / 根拠: research A1、A2、A4
      依存: T3
      AC: AC2, AC3, AC4
- [x] T5: 同じ接続選択に帳票ペインを加え、表示、取得、印刷、確認ダイアログ、終了時の復帰と保護データの消去を結ぶ。
      対象: `web/index.html`、`web/assets/{app,terminal,printer}.js` の接続選択と帳票ペイン（新規） / 根拠: research A5
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5
- [ ] T6: LinuxとWindowsで固定対向と実WebViewを通す。TLSの合否、Nodeなしの起動、既存端末回帰、取得と印刷取消の証拠を記録し、物理装置・macOSの確認範囲を台帳に結ぶ。
      対象: `scripts/terminal-webview-smoke.py` の両OSランナー、`crates/desktop/src/main.rs` の `DOM_PROBE`、`docs/reference/native-application-authority.md` / 根拠: research A5、A6、F8、F9
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6

T1の検証はLinux 664件、Windows 664件合格、Linux Clippy合格。許可拒否後に応答を送らず、後続の有効な判断で保留を解けることを実TCPで確認した。独立の有界duplexで部分送信、停止・期限と対向EOFを照合した。停止確認の除去と許可の早期解放はどちらも回帰試験が検出した。

T2の検証はLinux 79件、Windows 77件合格、Linux Clippy合格。保存設定の版、入力の形と保存先、型別オプション、ネイティブ装置名、TLS信頼の有無、受信・確認モードの上限を確認した。

T3の検証はLinux 84件、Windows 82件合格、Linux Clippy合格。固定対向で6件連続の帳票、CLEAR、保持境界、接続枠と補充、取得期限、資格情報ごとの停止を照合した。ログイン時の退役漏れと保持枠の混在は意図的な変更で回帰試験を失敗させて検出した。

T4の検証はLinux 87件、Windows 85件合格、Linux Clippy合格。日本語と複数ページ、HTMLの隔離・エスケープ、HPT全バイト、認可、本文枠の寿命、判断の重複・切断・送達を固定対向とHTTPで照合した。

T5の検証はLinux WebKitGTK・Windows WebView2各2回。保存されたプリンターを選び、帳票、実プレビュー、キーボードでの確認取消とフォーカス復帰、固定対向でのEOJ応答、終了時の本文消去を照合した。Windowsでは一時取得失敗と再読込、および送信前に通信結果を失った場面で別帳票を選んで戻る場合も確認した。

T6の途中検証ではLinuxの実WebKitGTKでプレビューからの保存と印刷ダイアログの取消を各2回、Windowsの実WebView2でプレビューから隔離先へのファイル保存を2回確認した。通常のWindows入力デスクトップでの印刷ダイアログ取消が未確認。コード点検は第2回の未解決指摘0件。証拠は `verification/native-printing.json`。
