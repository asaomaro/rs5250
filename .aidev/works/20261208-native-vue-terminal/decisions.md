# 決定記録

## D1: 既存Vueによる一連の端末利用を単一workにする
- 背景: Webの非流用が監査で判明し、Vue再利用規約が追加された後に利用者が再開を指示した
- 決定: full/autonomousで要求・調査・設計を行う。保存端末の選択から操作・切断を一つのworkにし、内部の変更はtaskで刻む。独立最終reviewとtask別commit/push、PRなしmain統合を守る
- 理由: ビルド/型/通信/描画を別workへ細分化して、接続できない部品だけで完了としない。事実調査はrootが直接行う
- 影響: 既存Webは受入経路の保全が確認されるまで削除しない。未コミットの利用者依頼とAGENTS冒頭追記は保持する

## D2: 元Vueを公式ツールでNodeなしにビルドする
- 決定: 開発時だけBun 1.4.5を用い、公式vue-tscとViteを同じ実行ファイルの子として直接起動する。Node shebangを通さない
- 根拠: scratchと所有ソースの両方でNodeなしPATHのbuildが成功。ソース169ファイルは固定HEADと一致、生成型261ファイルは出自を区別してsnapshotへ保存
- 影響: 元のruntime UI APIは後続taskでnativeへ結線する。ビルドの成功を端末受入へ加算しない

## D3: 入力制御の所有方式は利用者の判断前に変更しない
- 背景: 元ScreenGridはローカル編集を保持してAID時に欄を送るが、現Rustは各打鍵を処理する。URLの差替えだけでは元の入力制御を維持できないことを原典コードで確認した
- 当初: ~~判断待ち。T3は未着手~~。input-ownership.mdにA/Bの具体案、実装範囲、既存規約との関係を記録した
- 更新: 利用者の「引き続き作業を進めて」を、提示した推奨A案を継続する指示として扱う。利用者が「A」と回答したとの記録はしない。元Vueの入力制御を維持し、Rustに版付きdraft確定を追加する。旧designの毎打鍵接続は元Vueのローカル編集という原典事実と両立しないため撤回する
- 影響: 元Vueの入力制御の再構成を暗黙に承認しない。先行T1/T2は単独の境界整備として保存し、新Vueの受入に数えない

## D4: T3の安全な受理境界とVue全経路の結線を別タスクで確認する
- 元Vueを一連で使うworkの範囲は維持する。欄集合を受ける入口は重要な状態・秘匿・認可の変更であり、通常SBCSの限定入口と失敗時の原子性を先に独立点検してcommit/pushする。元のT3からこの部分をT3として切り出し、UI結線と必要な複合欄拡張をT4、元の結合確認をT5とする（全5タスク）
- T3の成功はVue操作の受入ではない。DBCS/Unicode/継続欄は明示拒否のままT4へ残し、全workの受入・進捗は加点しない。tasksの2回のdoccheckは既に使用しており、追加点検の上限を変更しない。計画差分をT3再点検と後続最終reviewへ渡す

## D5: 下書き確定は通常離脱と明示終了の検証経路を区別する
- T3の点検修正を「~~すべての変更欄に同じ離脱検査を掛ける~~」という一般則へ広げない。F10のACS原典と元Vue/native既存の終了経路により、受理したField Exit/±はその終了検査だけを通し、modulusの追加は行わない。終了申告が無い変更欄と、元のカーソル欄からの通常離脱の検査は残す
- T3の一括確定コアをT4で修正し、明示終了と、入力値を含まないカーソル変更の負例を追加する。ACS原典の手順という事実に基づく修正であり、実機測定済みとは記録しない


## D6: 元Vueの明示終了は整形前下書きとキーをnative確定へ渡す
- 背景: ScreenGridはField Exit/±の時点でローカル値を整形する。整形済み値へnative finishを再度掛けると右寄せ値が二重消去される
- 決定: 元の算法を保ち、sync後/AID前に整形前後・caret・実キーを通知するhookを追加。native tabだけRAMに保持し、再編集・版交代・取消で破棄する。満杯直後/複合欄は未対応を隠さず残す
- 理由 / 代替案: 整形済み値の直接信用やclient検証済みflagを採らず、Rustの既存finishで検証・正規化を一度行う。UIの現在のSBCS送信規則と同じく末尾の表示paddingは意味Nullと区別するためtrimする
- 影響: T4の原Editorへの最小hookとnative draft組立に限定。通常SBCSの右ゼロ寄せは実WebViewと合成wireで検証。旧版互換/自動移行は追加しない


## D7: 認証の公開にも世代を持たせ、終了前のsignin発行をlogoutで回収する
- 背景: T4 coding途中の対抗点検でshould 1。古いaccessがlogout後にuser/isAdmin/identityを復活させることを確認。systems/clientの世代管理だけではauth state自体の巻戻しを防げない
- 決定: access成功/失敗は取得世代一致時だけ公開。login/logoutで世代を切り替え、logoutはローカル所有を先に退役し、進行中signin応答によるCookie発行を待ってからDELETE。logout中の新規signinと定期refreshは開始しない
- 理由 / 代替案: 遅い応答を受けた後でタブを再クリアする方式では、認証画面そのものが巻き戻る。取得入口で古い完了を拒否し、Cookieを持つ認証変更は順序を守る
- 影響: 元auth storeのAPI境界へ限定。deferred成功/失敗・pending signin→logoutの3試験追加。世代ガードの負対照で回帰失敗、source bytes/mode復元。今回の途中点検はtask完了前の補助で、正式taskcheck/finalは未実施


## D8: 旧Bun起動のexit0をVue型検査の証拠から撤回し、公式変換を事前適用する
- 背景: .vue scriptへ故意のnever代入を入れても旧vue-tsc/bin起動がexit0だった。固定版Volar runTscはfs.readFileSyncを差し替えてTS入口を変換するが、BunのCJS読み込みはこのhookを使わなかった。TSファイルは検査されてもVue script/templateは抜けていた
- 決定: 過去T1〜T4の「Vue本体の型検査成功」という解釈を撤回する。build/Viteの実行成功や実GUI/wireの観測は有効のまま。ui/typecheck.tsで公式Volar transformTscContentを一時入口へ事前適用し、公式vue-tsc.runのpluginとcompilerで検査する。生成入口はTypeScript lib隣へ置き親が削除し、Nodeを起動しない
- 理由 / 代替案: Node導入・独自Vue compiler/型検査器・型検査省略は採らない。公式配布の変換処理をBunの読み込み前へ移す。原典は導入済み@volar/typescript/lib/quickstart/runTsc.jsとvue-tsc/index.js。script/templateの2つの型エラーの負対照で検出を確認し、元source bytes/modeを復元
- 影響: build/typecheck入口とREADMEを更新。新しい検査で見つかった6箇所の未結線WS送信はsource editorを変えずnative能力ガードで修正。修正後の公式型検査とViteが成功。新旧checkerの成功を混ぜず、Windowsの同入口は未検証

## D9: 端末APIの409 STALE_DISPLAYを事前拒否として扱い、実応答のerrorキーも固定コード受理する
- 背景: cross点検round1でHTTP 409 STALE_DISPLAY時の誤切断、round2で実サーバーの端末エラー応答形式 `{"error": "STALE_DISPLAY"}` と `NativeApi.decode()`（`code`のみ参照）の不整合を検出
- 決定: `NativeTerminalClient.input()` は `409 STALE_DISPLAY` でセッションを切断せず `'stale'` を返して次ポーリングへ追従する。`NativeApi.decode()` は `code` 不在時に `/^[A-Z_]{1,64}$/` に一致する `error` も固定コードとして受理する
- 理由 / 代替案: 任意エラー本文の露出防止を維持しつつ、access/settings系の `code` と terminals系の `error` の双方と整合させる。cross点検が上限2に達したため、修正・回帰テストの最終確認は 60 review に委ねる
- 影響: `ui/src/native/api.ts`, `ui/src/native/terminal-client.ts`, `ui/test/native-terminal-client.test.ts` のみ。既存の切断・非再送契約は不変
