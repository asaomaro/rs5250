# 作業計画 — TN5250の端末能力とTauriのWebView入力

各タスクでLinuxとWindowsネイティブの対象経路を実行し、独立点検とローカルコミットを済ませてから進む。ACSの再測定はresearch F1、ホストが機能を選ぶ契約はdesign D1・D4に基づく。

- [x] T1: 標準／拡張プロファイルをD9/70に結ぶ
      対象: crates/tn5250/src/datastream/query_reply.rs、session/config.rs、tests/session_query.rs
      AC: AC1, AC2
      検証: 標準と拡張の8構成ずつ、D9/72、端末型、構造化フィールド長、予約とHTML DDS
- [x] T2: 公開TCPでホストの能力選択と拡張操作を検証する
      対象: crates/tn5250/tests/display_session.rs または独立した公開TCP試験、機能対応表
      依存: T1
      AC: AC1, AC2
      検証: 標準画面と拡張画面、両寸法、ホスト選択と対応する操作・返信、旧版拒否と切断
- [x] T3: Rust HTTPでローカルの端末接続・版・マスク投影を提供する
      対象: crates/server/src/lib.rs と端末モジュール、HTTP境界試験
      依存: T1, T2
      AC: AC2, AC3, AC4
      検証: 予約・完了・取消・入替、Host・Origin・ハンドル、版付き操作、サイズ、暗黙の権限付与の拒否、秘密の非露出
- [x] T4: 同一オリジンの画面とキーボード・マウスを実装する
      対象: web/index.html、web/assets の画面と入力モジュール、Tauriの起動・終了への接続
      依存: T3
      AC: AC3, AC4
      検証: 標準／拡張の接続導線、物理セル・窓・罫線・選択とバー、カーソル、Tab・矢印・IME確定、マウスと取り消し、フォーカス、切断
- [x] T5: 両OSの実WebViewと合成ホストを端から端まで検証する
      対象: scripts のLinux／Windows WebView入力試験、起動確認、公開文書
      依存: T1, T2, T3, T4
      AC: AC1, AC2, AC3, AC4, AC5
      検証: Standard／Enhanced、Rust・TauriとNode.js無しPATH、実WebKitGTK／WebView2のホスト返信、エラー・接続終了と未検証範囲
- [x] T6: カーソルの描画とIME座標を分け、非表示欄の変換途中も秘匿する
      対象: screen/model.rs、HTTPの画面投影、WebViewの入力位置とCSS、合成試験
      依存: T3, T4, T5
      AC: AC3, AC4
      検証: 元の非表示範囲、非表示カーソルの座標、画面が入れ替わる際の秘匿、両実WebView
- [x] T7: WebViewでバーの物理描画・クリック・ドラッグの座標と寿命を保持する
      対象: TN5250のバー計算とスクリーン投影、HTTP、WebView、両OSの端末試験
      依存: T3, T4, T5, T6
      AC: AC2, AC3, AC4, AC5
      検証: 縦バーの実列、横バーの行またぎ、折り返し部分の解放、部分復帰と同位置再描画、画面外への離脱・再入場でのクリック取消、版とワイヤ
- [x] T8: バーと同じ物理セルのDDS罫線をWebViewに表示する
      対象: web/assets/terminal-screen.js、scripts/terminal-webview-smoke.py
      依存: T7
      AC: AC2, AC4, AC5
      検証: バーと同じセルにホストが定義した赤い罫線と隣のバーを両OSで画素検査する
