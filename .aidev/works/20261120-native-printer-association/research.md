# 調査 — ネイティブ5250端末と関連プリンター

## 調査の問い

ACSは装置名による指定と、プリンター接続を使った指定をどの順序で行うか。表示やプリンターの接続が終わったときの所有関係を確認し、Rustの実装と検証の入口を特定する。

## 判明した事実

- F1。ACS配布物の `acsbundle.jar` に含まれる `plugins/emulator/acshod2.jar` を開き、`com.ibm.eNetwork.HOD.AssociatedPrinterSession5250` をCFRで確認した。装置名での関連付けは、その名前を表示設定の関連装置名として設定してから端末を作る。プリンター接続を関連付ける場合は、`CommEvent` のプリンター側でワークステーション名の準備を確認してから、`createTerminal` がその値を表示端末へ渡す。先行接続が同じ方式の装置を既に開いていれば、その接続からワークステーション名を取り出す。
- F2。同クラスの `CommEvent` と `sessionLabelEvent` は、表示側の通信が止まったときのプリンター通信停止と、表示を閉じたときのプリンターセッション閉鎖を別の条件で制御する。別の使用中表示があるかの判定は `isOtherDisplayAssociated` で、同じホストと関連装置名で通信中の他の表示を見つける。先行のTypeScript実装は手動または常駐のプリンターを保護するため、`associated-printer.ts` で使用中の表示と常駐を確認する。複数アプリ利用者でもACSの単一GUIの所有範囲と同じとは限らない。
- F3。ACSの `com.ibm.eNetwork.ECL.tn5250.NVT5250` の環境応答で、`IBMASSOCPRT` の値は設定済み名前の低位バイトから作る。Rustの `telnet::options::TelnetOptions::associated_printer` と `telnet::environment::Descriptor::Associated` が既に同じ低位バイト表現を持つ。先行のACS比較とRust Telnet固定対向でこの変数を検証済み。アプリの高水準接続を担当する `session::config::DisplayOptions::prepare` は現時点でその値を受け取らない。規格では、端末作成より前に関連名を渡せるようNEW-ENVIRONを処理し、装置説明に存在する最大10文字の名を申告する。 [ACSとワイヤの先行検証](../20261114-native-tn5250-wire/acs-probe.md) [RFC 4777 §4](https://www.rfc-editor.org/rfc/rfc4777.html#section-4)
- F4。Rustの `printer::core::PrinterStartup::Ready` は、ホストから取得した装置名を持つ。`PrinterSession` は起動完了と装置要求待ちを区別する。アプリのプリンター台帳は秘密保護のため装置名をHTTP要約には出していない。関連付けはアプリの所有タスクの内側でその値だけを使える。空名、予約競合、TLS拒否、始動期限と実際の完了を分けて扱える。
- F5。 `SettingsStore::{resolve_session,configuration_revision}` は同じ所有範囲の値を検証し、版を返す。`SettingsApi::resolve_saved` は設定所有者で接続計画を準備し、装置の表示・プリンター用のTLS信頼を同じ専用CAから作る。台帳は現在、表示とプリンターの所有タスクおよび接続枠を独立して持つ。取得、開始、終端公開とGrant失効がネイティブ作業の寿命を管理する。関連付けを完了させるために、設定選択を台帳の外で任意に二度解決すると途中で版が変わり得る。
- F6。現在のWebは `terminal.js` で一つの主接続を選び、`printer.js` が帳票文書・出力判断を所有する。既存のプリンターAPIは操作元と作成元のGrantを照合して帳票本文を公開する。表示を維持した切り替えでは、主接続と関連側のポーリングおよびフォーカスの寿命が別に必要になる。先行手動画面のLinux実印刷取消と両OSのファイル保存は確認された。Windowsの実印刷取消は別項目で検証待ち。
- F7。先行の検証設定に専用の実機プリンター装置・帳票資産は無かった。今回も許可済み資産の追加を確認していない。ACS原典と固定対向で成立を確認し、実機への物理印刷は未確認として残す。 [先行プリンター検証](../20261120-native-printer-application/verification/native-printing.json)

## 実装アンカー

- A1。 `crates/tn5250/src/session/config.rs::DisplayOptions::prepare`、`crates/tn5250/src/telnet/{options,environment}.rs`、`crates/tn5250/tests/environment_contracts.rs` が直接申告の入口。
- A2。 `crates/server/src/settings/{model,store}.rs` と `application/settings.rs::{resolve_saved,resolve_display,prepare_printer}` が同一設定とTLSの入口。
- A3。 `crates/server/src/printer/mod.rs::{Registry,Entry}`、`crates/server/src/terminal/registry/{mod,runner}.rs`、`crates/server/src/application/mod.rs::Api::drain` が寿命と資格情報の入口。
- A4。 `crates/server/src/application/{terminals,printers}.rs` と `web/assets/{terminal,printer}.js` が関連先の認可済み投影と切り替えの入口。
- A5。 `crates/server/tests/server.rs` の `configured_printer`、`terminal_host_reply`、所有枠の固定対向と `scripts/terminal-webview-smoke.py` が両OS検証の入口。

## 設計への申し送り

直接指定では既存の環境応答を使う。管理付きの場合はプリンターが返した有効な装置名を得るまで表示を開始しない。表示とターゲットは同じ設定スナップショットから解決する。表示から起動したプリンターと独立に開いたプリンターを識別し、終了・失効・例外で一緒に使う表示の数を正しく減らす。設定・Grant・接続の秘密をWebViewの関連先ラベルに含めない。

## 着地後に確認した関連付け失敗時の差

- 移行元 `packages/server/src/ws-handler.ts::prepareAssociation` と `startAssociatedPrinter` は、対象不正・開始失敗・期限切れを通知する経路を持つ。装置名が得られたときに関連名を設定し、得られない場合も表示を開く。共有中・常駐中の停止判定は `packages/server/src/associated-printer.ts` に分かれている。
- ACS同梱 `acshod2.jar` の `AssociatedPrinterSession5250::{startTheTimer,run,createAndRunTerminal}` を直読した。正のタイムアウトを設定したタイマーが満了し、表示がまだ始まっていない場合は表示を起動する経路がある。`createTerminal` の装置名確定時の経路とは別に動く。これはコード上の確認で、条件ごとのワイヤと通知は未計測。
- 現行Rustの `terminal::registry::runner::run_associated` は装置名取得の期限切れや失敗で表示の起動を失敗させる。この差は当初調査の比較表に記載されていなかった。固定対向では現行Rustの失敗扱いを確認済み。ACSにも同じ失敗扱いを求められるという根拠にはならない。ACSのタイマー経路と表示側のワイヤを確認し、関連付けの失敗と表示自身の認可・TLSの失敗を区別して扱う。
