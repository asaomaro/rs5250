# 調査 — TN5250の端末能力とTauriのWebView入力

## F1. 申告値の再測定

ACS同梱の `plugins/emulator/acshod2.jar` の `DS5250::processWSF` とENPTUIの有効化条件を確認した。既存の合成GDS観測を別のJVMで2回実行し、セッション種をCCSID 37／939、寸法を24×80／27×132、Unicodeを有効／無効、ENPTUIを有効／無効にした16構成を確認した。D9/70・71・72を含む96件は2回で一致し、既存F7の記録とも一致した。別経路の直接呼び出しは96件中80件が合成GDSと一致した。差分の16件はD9/72の不正照会に対する完全なGDS否定応答が、直接呼び出しでは生成されない場合だった。

D9/70の68バイトの構造化フィールドを先頭から数えると、47は寸法に応じて0x11または0x31。50と51は拡張で0x0F・0xC8、標準で0・0。58と59は拡張かつDBCSの場合に1・1、他は0・0。65のHTML DDSは今回の構成では0。CCSIDとUnicodeは5・27〜33・43・49に既存と同じ形で反映された。既存の測定資産は `20261119-native-tn5250-device-capabilities/verification/acs-query-observations.json` を使う。

## F2. 申告ビットが許可するホスト操作

IBMの受信側定義では、構造化フィールド50と51が能力4・5に相当する。能力4の0x02が窓・選択欄・バー・画面印刷・保存と継続や強調を一括で有効にする。0x08がポインター、0x04がGUI文字、0x01が窓向けWECを示す。能力5の0x80はD9/54・55と語送り・DBCS継続の組、0x40は全点指定の窓／選択欄／バー。ACSが返す能力5の0x08について、公開IBM APIの記述では予約ビット。58と59は罫線バッファ数と罫線コマンドの型に相当する。 [IBM Query 5250 API](https://www.ibm.com/docs/en/i/7.5.0?topic=q-query-5250-qsnqry5250)

## F3. Rustの既存入口

`DisplayOptions::prepare` が画面寸法・Unicode・CCSIDとTelnetの初期値を決める。`Conversation::consume_effects` がD9/70の指示に対し `query_reply` を呼ぶ。`DisplaySession` は公開済み画面の版と型付き `Interaction` を照合し、内部の編集とホスト応答を所有する。公開モデルにマスク済みのセル、罫線、窓、選択肢、バー、カーソル可視性がある。既存 /healthz とTauriの同一オリジン制限、設定ストアの `resolve_session` はそのまま調査の起点になる。

## F4. WebViewの検証経路

既存のLinux起動検証は専用Xvfbを使える。環境にX11とXTESTの共有ライブラリーがあり、Pythonから当該専用画面の入力を試せる。既存Windowsの起動検証はネイティブTauriのウィンドウとDOM描画を別々に観測する。操作の検証では対象アプリの入力とホスト返信を対応付ける。現在の環境で拡張専用DSMとmacOS実機は未確認。

## F5. キーボードとポインターの規範

APGのグリッドは画面内に一つの入口を置き、矢印をセルまたは編集ウィジェットに明示配分する。5250はホストの次欄とAIDが操作契約なので、端末内Tabと矢印はRustへ渡し、ブラウザーからの離脱は別の案内可能なキーとツールバーを設ける。接続フォームではネイティブHTMLのTab／Enterを使い、成功時に端末へ、切断時に接続ボタンへフォーカスを返す。 [WAI-ARIA APG Grid](https://www.w3.org/WAI/ARIA/apg/patterns/grid/)

W3C Pointer Eventsでは `pointerup`、`pointercancel` とcaptureの解除を関連付ける。後続のclick系も配信され得る。ホストのPressとClickはdown/upから一度ずつ作り、DOMのclick系の重複をホストに送らない。入力が取り消された場合を検証する。 [W3C Pointer Events](https://www.w3.org/TR/pointerevents/)

UI Eventsは変換中と確定のキーを `isComposing` と `compositionend` で扱う。実際のWebViewの配信順と公開セッションの一括入力を照合し、確定と取り消しのキーにAIDを重ねない。シミュレートされた文字列とOSのIME入力の実証はそれぞれ明記する。 [W3C UI Events](https://www.w3.org/TR/uievents/)

移行元のUIガイドでは、ホスト窓の装飾を物理セルの上へ重ね、入力のヒット判定を変えない。ネイティブキャレットはIME候補の位置に使い、カーソル投影とは独立にする。新しい描画でもこの性質を維持する。Windowsの既存WebView2計測は所有プロセスへDevTools Protocolからキーを送り、DOMと別の観測を返している。T10-18の検証では配布用の動作にデバッグ権限を加えず、検証プロセスだけでWebView2への入力を有効にする。検証のキー入力とOSのIME操作は記録を区別する。
