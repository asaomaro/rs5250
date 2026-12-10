# 調査: 元Vueとnative端末の接続

## 調べた問いと事実
- F1: 元VueはHEAD c4b69ea4dd84aedf6a016b81a8656806d6867157。App・LoginView・LauncherPane・EmulatorPane・ScreenGrid・各store/styleは既存資産。main.tsはcreateApp(App)とテーマ/外観/表示初期化を所有する。監査結果20261205-web-reuse-audit-result.mdを起点に一次コードを再読した
- F2: Nodeなしビルドを実測。公式配布のBun 1.4.5を/tmp/rs5250-vue-researchに展開し、元web-ui/src/public/index/embedとtsconfigをscratchへ複製、元node_modulesを読取参照した。Bunで既存Vite 8.1.4とplugin-vue/公式compiler-sfc 3.5.39を実行し、PATH=/no-node-runtimeでexit0。元repoと製品は変更しない。272moduleを変換し、main/embedのHTML/CSS/JS/fontを生成。これはビルドだけの証拠でRust API接続の合格ではない
- F3: Bun公式のVite手順は--bunでnode shebangの実行を避ける。本試行はさらにBunの絶対パスとvite/bin/vite.jsを直接指定し、--configLoader nativeで元node_modulesへの設定cache書込みを避けた。https://bun.sh/guides/ecosystem/vite と https://bun.com/docs/runtime を確認。Bunは開発ツールに限り製品へ同梱しない。Node API互換のツール実装とNode実行ファイルの依存は区別する
- F4: 元Appはworkspace/systems/auth storeを使う。auth storeは旧/api/me/login/logout、systems storeは旧設定API、session-controller/ws-clientは旧/WSメッセージを直接使うため、そのまま配信して接続が動くわけではない。APIアクセスを現Rust契約へ変更する必要がある。サーバーへ旧APIの応答shimを復活させる必要はない
- F5: native APIは/api/access、/api/access/sessions、/api/settings、/api/terminals。settings snapshotはversion/configuration、共有/個人scopeをサーバーで認可。接続と入力はgrantと版で制限され、結果不明と再送禁止の契約がある。application/{access,settings,terminals}.rsとterminal/{screen,input}.rsを直接確認
- F6: 元ScreenGridはDOM/inputとnative caret、選択・貼付・IMEの制御を所有し、EmulatorPaneはuseKeymap/useCursor・session-controller・マクロへ接続する。一方native DisplaySessionは各打鍵とカーソル・AIDをRustの版付き入力として処理する。ブラウザーとRustで同じキーを二重に編集してはならない
- F7: 現HTTP公開画面はマスク済みcell、grid/window/selection/scrollbar、カーソル・input_masked等を投影するがfield定義をHTTPに出していない。元ScreenGridのsnapshotはfield metadataとセル種別・表示設定を参照する。公開native PublicScreen::fields()は本文を持たないFieldSpecを持つ。元UIのモデルへの写像はクライアント内部の表示境界として設計し、旧サーバーAPIの互換としない。秘密・raw-bearing modelをHTTPへ出さない
- F8: 元の機能一覧にはホストサービス等の未結線機能がある。既存コンポーネント自体は保持しつつ、nativeで実行できない操作は能力・未対応表示で区別する必要がある。旧データの自動読込は再導入しない。テーマ等の通常保存は新しい製品用namespaceとして定義する

## UIの規範と不変条件
元App/Launcher/EmulatorPaneの開閉・キーボード・focus・画面枠を正典として直接再利用する。新しい別画面や独自Canvasで代用しない。元UIガイドと実装に沿って比較する。現Webは受入と回線所有・秘密消去が確認されるまで削除しない。

## 実装アンカー
- A1: 元packages/web-ui/{src,public,index.html,embed.html,vite.config.ts,tsconfig*.json}と元base/ebcdic/scs/tn5250のブラウザー入口。UIの直接再利用とNodeなしBun/Vite build。再利用ソースと必要変更をprovenanceで追跡する
- A2: crates/server/src/terminal/screen.rs::View::project、tn5250::screen::model::PublicScreen::fields、application/{access,settings,terminals}.rs。公開metadataと認可・版付き入力境界
- A3: 元web-ui/src/{main.ts,session-controller.ts,ws-client.ts,stores/auth.ts,stores/systems.ts,stores/sessions.ts}とcomponents/{App,LauncherPane,EmulatorPane,ScreenGrid}。接続差分とnative入力所有の結線
- A4: scripts/terminal-webview-smoke.pyとnative-authority-smoke.py。既存固定対向・認証・描画観測を再利用。VueのDOMを検証して新Canvas試験を成功扱いしない

## 未確認と後続
BunビルドのWindows実行、元Vueとnative表示の全field対応、実OS入力と元画面の画像比較、再利用後の機能回帰は未確認。scratchのbuild成功だけで通常製品やNodeなしの独立再ビルドを受入済みにしない。

## F9: 下書き確定の所有境界（root一次確認）
元ScreenGrid::onInputKeydown/onPasteとsession-controller::sendKey、元session::setFieldを直接確認。前者はローカル編集をAIDへ束ね、後者は隠し保持・文字検証・幅確認後に設定する。現native datastream/input::InputActionに欄確定操作は無い。session/conversation::State::interactは同じ版/gateの下でinput_atとforward_effectsを処理する。input/dispatch::input_innerは一候補を所有し、character::classify/encode、edit::modified、validation、aid::send、commit_inputへつながる。新draftもこの所有境界と検証を共有する必要がある。
ACS配布物からscratchへPS5250を展開し、CFR 0.152で原典のprocessAIDCode（582〜648行）を直接読んだ。確認した事実はMF→符号/右調整のFE→modulus→CA例外付きMEの検査後にsendAidへ進む手順。表現は持ち帰らない。実機の新しい測定は行っておらず、入力体験やワイヤの成功は未確認。

## F10: 元Vue結線で必要な追加metadataと終了操作の区別
- ScreenGrid/EmulatorPaneは欄の値だけでなく、Home位置・SOHのCA指定・cursor-input-only・語送り・Either状態・欄終了の状態を使う。元buffer::snapshot/fieldValue、ScreenGrid::logicalFromCells/fieldExitKey/fieldSignKey、EmulatorPane::noteFieldExited/離脱watchをrootが直接読んだ。nativeのInputStatus/FrameField/DisplayStateを同じpublicationで公開する境界を追加し、UIで既定を推測しない。実効CCSIDはmutableな保存設定からでなくSessionのDisplayStateから得る
- ACS原典PS5250::moveCursorWithMandFillCheck（1642行以降）とprocessFieldPlusMinusAndExit（4148行以降）を直接確認した。前者は欄を跨ぐ移動にMF/modulusを掛ける。後者は自分のMF/符号/整形検査後に次欄へ直接移り、その移動でmodulusを追加しない。表現は持ち帰らない。元EmulatorPaneのviaFieldExitによる離脱検査抑止と、native navigation::completion_keyもこの区別を持つ
- 新draftはcompletion省略で通常離脱を回避させない一方、受理した明示終了へ追加のmodulus検査を掛けないよう区別する。元のカーソル欄から最終欄へ移るだけの要求も既存leavingで検査する。今回の証拠は原典・native単体・合成対向で、ACS/実ホストでの新しい測定は未実施
