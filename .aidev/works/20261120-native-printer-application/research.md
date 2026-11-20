# 調査 — ネイティブ5250プリンターのアプリケーション接続

## 調査の問い

- ACSが帳票を受信し、出力とホスト応答を確定する境界を確認する。
- アプリの所有権、出力操作の失効、帳票の公開と保持量を既存Rust実装から結べるか確認する。
- 同じ帳票をLinux、Windows、ブラウザーでプレビューし、ファイル取得と印刷の取り消しを確認する入口を探す。

## 判明した事実

- F1。配布の `acsbundle.jar` 内の `plugins/emulator/acshod2.jar` にある `DS5250P::{processScs,endOfRecord,processClear}` と `PSNVT5250P::{endOfRecord,sendPrintData,processPrinterError,cancelPrintJob,sendEOJ}` をCFR出力で確認した。ACSは通常の出力処理を終えてから受信への応答を送り、出力エラーを処理中は応答を保留する。明示の再試行が同じデータを再処理する。取消は保留を解消する。入力レコードのフラグ、EOJとCLEARの扱いは先行workが直接処理とGDS経路を各2回照合した。Rustの保留はジョブEOJの明示判断を対象にしており、ACSの物理出力のタイミングと同一という根拠にはならない。 [ネイティブプリンターの調査](../20261119-native-tn5250-printer/research.md)
- F2。 `crates/tn5250/src/printer/{client,connection,job}.rs` は装置宣言とHPT、境界付きSCS復号、完了とCLEAR、ホストEOF、EOJの保留と送信確認を所有する。`PrinterSession::next_job` は有界なキューからジョブを移す。`submit_decision` は現在の `PrinterOutputToken` と接続内ジョブ番号を受付時と消費時に照合する。受理した操作は `NotSent`、`PossiblySent`、`Flushed` を返す。 `Worker::reply` は停止の選択を持ち、`PrinterSession::close` はタスク終了を待つ。現在のプリンター判断はアプリ資格情報を持たないため、受付時の認可だけでは取り消しとネイティブ送信の競合を保証できない。保留中のCLEARは後着入力として保持し、先行EOJへの応答後に処理する。 `explicit_cancel_replies_to_the_held_eoj_before_later_clear_and_data` がその順序を固定対向で確認している。先行TN5250表示は `terminal::registry::RegisteredTerminal::admit_step` と `DisplaySession::submit_guarded` でこの競合を制御する。
- F3。 `settings::SessionKind::Printer` はネイティブ文書に保存でき、`GET /api/settings/sessions/{id}` はプリンターの種別を示す。`SettingsStore::{resolve_session,shared_printer_policy}` は所有者と共有の境界を検証する。 `PrinterPolicy` に自動出力パスとフラグがあり、管理者／ローカルの共有設定としてのみ保存できる。現在の端末HTTPはプリンターを起動しない。`SettingsApi` は起動時に読んだDERからネイティブTLS信頼を作り、TN5250のTransportConfigを構成できる。自動出力の実行とホスト資格情報のCPU・通信は既存設定を勝手に変更する理由にならない。
- F4。 `Api::drain` は開始を止め、操作終了を待ち、期限後に回収を要求する。`Api::publish_for` は応答の一度限りの引渡し時に要求元と作成元の資格情報を照合する。保存端末は引渡し直前にエントリーの閉鎖状態をロックし、並行本文枠を最後のバイト参照まで保持する。プリンターでも出力未確定と保護本文の公開を分けて、この順序を共有できる。
- F5。 `crates/scs/src/spool_html.rs::render_spool_html_with_limits` は本文・ラベルをエスケープし、SCSの論理ページから自己完結したHTMLと印刷スタイルを生成する。`crates/scs/assets/spool.css` に印刷時のページ区切りがある。レンダラーは外部資産とスクリプトを要求しない。`ScsLimits` の既定HTML上限は32MiB、既定入力は64MiBで、複数のアプリ接続にそれぞれ既定値を割り当てると総量が大きいため、アプリの保持条件を決める必要がある。 `PrinterContent::HostTransformed` はバイト列を保持し、論理ページとして処理する入口を持たない。
- F6。移行元 `PrinterPane.vue::printReport` は同じHTMLレンダラーを使う別ウィンドウを開いて印刷する。新しいTauriは `crates/desktop/src/main.rs` の `on_new_window` で新ウィンドウを拒否する。現在の静的HTMLのCSPは、同一オリジンの資産、他のサイトによる埋込み禁止、object禁止を指定する。帳票をHTML応答として提供する場合は、帳票のCSPと許可された親を明示できる。ファイル応答は `Content-Disposition` の添付と製品が決めた名前を使える。 [HTMLのダウンロード](https://html.spec.whatwg.org/multipage/links.html#downloading-resources) [RFC 6266](https://www.rfc-editor.org/rfc/rfc6266.html)
- F7。HTML標準の印刷は利用者のダイアログを許し、返値は物理印刷の成否を伝えない。サンドボックスのモーダル禁止は印刷を止める。WebView2にはプレビューとOS印刷を開くAPIがあり、ダイアログ表示とプログラムによる結果取得は別入口。WebKitGTKにも印刷操作、ダイアログ応答と失敗シグナルがある。ブラウザーのサンドボックス付きフレームからの印刷とワーク内のフォーカス復帰は両エンジンで固定対向を使って確認する。APGのモーダルは内部にフォーカスを入れ、Escで閉じ、起点へ戻す規則を持つ。 [HTMLの印刷](https://html.spec.whatwg.org/multipage/timers-and-user-prompts.html#printing) [WebView2の印刷](https://learn.microsoft.com/en-us/microsoft-edge/webview2/how-to/print) [WebKitGTKの印刷ダイアログ](https://webkitgtk.org/reference/webkit2gtk/2.39.7/method.PrintOperation.run_dialog.html) [WAI-ARIAダイアログ](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)
- F8。 `.env.verify` は検証先と平文指定を持ち、専用プリンター装置・帳票ライブラリーの識別子は設定されていない。前workはACSの合成測定、受信・返信の固定対向を記録した。公開ホストへプリンター装置の作成、帳票の生成や取消、物理送信を行う条件は未確認。固定対向でネイティブとWebViewを確認し、実物理出力は台帳に残す。 [先行ネイティブ試験](../20261119-native-tn5250-printer/test-result.md)

- F9。独立したGTK WebKit2で、同一オリジンのサンドボックス付きプレビューに印刷を要求すると、エンジンの印刷シグナルに到達することを2回観測した。シグナル側で中断したため、実ダイアログと物理出力は未測定。Tauriの実WebViewとWebView2での確認は検証工程で行う。

- F10。ACSの `NVT5250` のHPT用の申告表はモデル用の `IBMMFRTYPMDL` を持つ。保存値は `*HP4` のような識別子に絞り、ネイティブ申告が落とすラベル接尾辞を受け付けない。対応モデルはホストで決まる。 [IBMのHPTモデル識別子一覧](https://www.ibm.com/support/pages/printer-model-settings-host-print-transform-hpt)

## 影響範囲と実装アンカー

- A1。 `crates/tn5250/src/printer/client.rs::PrinterSession::{submit_decision,next_job,close}` と `Worker::reply` は保留の認可と送達の起点。
- A2。 `crates/server/src/application/{settings,mod,terminals}.rs` の `SettingsApi::prepare`、`Api::{drain,publish_for}` と `crates/server/src/terminal/registry/mod.rs` の所有・閉鎖・本文保持を再利用の起点にする。
- A3。 `crates/server/src/settings/model.rs::Session` と `settings/shared.rs::PrinterPolicy` が設定種別と信頼設定の根拠。
- A4。 `crates/scs/src/spool_html.rs::render_spool_html_with_limits`、 `crates/scs/assets/spool.css`、`crates/tn5250/src/printer/job.rs::PrinterContent` がプレビューとファイルを作る起点。
- A5。 `web/index.html`、 `web/assets/{app,terminal}.js`、 `crates/desktop/src/main.rs::DOM_PROBE` と `scripts/terminal-webview-smoke.py` が同じログイン状態・WebViewの実行検査を使う起点。
- A6。 `crates/tn5250/tests/printer_connection.rs`、 `printer_session.rs`、 `tests/support/printer_wire.rs` が合成相手の起点。両OS実機装置の入口は未特定。

## 設計への申し送り

受理済みの効果は一つのネイティブ所有者で結末を観測する。権限の失効、HTTP通信の取消、WebViewのダイアログ取消、物理印刷の完了は別の状態。帳票HTMLの保持、同時レンダリング、返却本文の上限を分ける。プレビューと取得には同じSCSレンダラーを使い、ホストからの文字や変換済みバイトにブラウザー内の実行権限を与えない。ブラウザーから検知できない物理出力に、ホスト応答を結び付けない。
