# タスク検証

## T1: 既存Vueの所有ソースとNodeなしbuild

- source HEAD c4b69ea4dd84aedf6a016b81a8656806d6867157のソース・資産169ファイルをgit objectとのbyte一致で確認。生成済み型261ファイルは固定snapshotとして区別し、元HEADから生成されたとは主張しない
- 公式Bun 1.4.5、Vue/compiler-sfc 3.5.39、Vite 8.1.4、vue-tsc 3.3.7、TypeScript 6.0.3、zod 4.4.3。依存lockを保存。NodeなしPATHで~~公式vue-tscの型検査~~（旧起動はVue本体未検査。D8で訂正）後、Vite buildがexit0
- 実行: `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts`。子も同じBun絶対パスとNodeなしPATH。main/embedと元のCSS/fontを生成
- 起点の元Vue scratch buildとowned buildの生成ファイル名・サイズが一致。元の画面とブラウザーhelperを置き換えずにビルドした証拠で、native接続や操作・外観の受入ではない
- 初回の型検査ではbrowser helperのtype-only相対参照が見つからず、`rootDirs: [browser, types]`で共通構造を参照するよう修正。Zod由来の型推論に必要なdev依存を元の版へ固定して型検査を成功させた。元Vueソース本体は変更していない

初回の実出力の抜粋:

```text
browser/ebcdic/tables/ibm930-sbcs.ts(5,32): error TS2307: Cannot find module '../table-types.js' or its corresponding type declarations.
ui/src/macro-engine.ts(38,37): error TS7006: Parameter 't' implicitly has an 'any' type.
```

- 関連差分はbuildとソース取込のみ。12月4日規約に従い、このtaskの個別taskcheckは追加せずcrossで境界を点検する。独立doccheckは上流4工程で指摘0。製品全量テストは未実行
- 既存webの配信は維持。Node版server実装は取り込まず、元repoは通常buildの依存から外した。native結線/旧保存namespaceと不要な互換処理の除去/Windowsbuildは後続であり、受入加点しない

## T2: native公開画面とAPI境界

- `cargo test -p ts5250-server --lib terminal::screen --offline --locked` — 3 passed、hidden cellのマスク前後・本文なしfield metadata・progression区別を確認
- `bun test ui/test/native-api.test.ts` — 5 passed。元URLへのfallbackなし、stale非再送、不正role/handle、設定scopeの非昇格を確認
- 既存`native-authority-smoke.py`のfresh合成accountとowned serverをそのまま再利用し、`ui/test/native-api-live.ts`で実HTTPの未認証→signin→personal設定→不在session拒否→logout→失効を通した。子はNodeなしPATH、fixed分類だけ出力。実機へは接続しない
- 公式vue-tscでnative APIモジュールを含む所有UIの型検査が成功。Rustの対象ファイルをrustfmtで確認
- 実HTTP初回は、試験側のCookie jarがlogoutのMax-Age=0を空値Cookieとして再送し400になった。削除属性を守るfixtureに修正し成功。clientのerrorは実serverのcode欄、logoutは/access/sessions/current、local identityはid未付与という現契約を一次コードで確認して揃えた
- 独立T2点検: CHECK ok / FINDINGS 0。公開metadataはPublicScreen/FieldSpecから同じ版で取得し、rawやfield本文を追加しない
- native Vueの実操作はT3/T4へ残る。これらの対象試験を全体・両OS受入に読み替えず、進捗は加点しない

## 設計差し戻し

T3の接続前に元Vueの編集所有とnative InputActionの違いを具体化した。input-ownership.mdを独立点検（指摘0）し、利用者にA/Bを提示。design/architecture/tasksの承認はCLIで取り消し、T3/T4を未完了で保持する。製品配信先を変更せず、progressの受入状態は変更なし。

## T3: 下書きのnative受理入口と元認証storeの接続
- A案で設計を再開し、design/architecture/tasksの2回目の独立doccheckは各0件。元の4タスク計画はD4で5タスクへ更新。tasksの3回目doccheckはCLIが上限2で拒否したため追加ラウンドを作らず、計画差分をT3再点検と最終reviewへ渡す。workの範囲は元Vueで接続→操作→切断のまま
- 通常SBCS欄の型付き位置編集・Null/保持参照/Dup/FieldMark・欄終了・最終カーソル/AIDを一候補で扱う。既存native character/edit/validation/aidとSessionの版/admission/期限/送信結果を共有。DBCS/Unicode/継続欄・属性等の複合編集は明示拒否し、T4での残件。文字打鍵の再生や旧sentinelのサーバー解釈は追加しない
- `cargo test -p ts5250-tn5250 --features client --lib --test display_session --offline --locked`: 402 unit +25 loopback Session成功。その後のcompletion owner/離脱対象/HostError alarmの限定変更は `cargo test -q -p ts5250-tn5250 --lib --offline --locked datastream::input::draft`: 10成功。全workspace/両OS/全examplesは繰り返さない
- core負例: 後続欄不正の全体rollback、bypass/範囲/重複/保持参照の逸脱、補助hidden formatから可視桁への移動、入力予算超過。正例: 複数欄で中間auto-enterなし・単一AID、masked保持・候補基底の保持、native欄終了。最終カーソル別欄でMF/modulusを回避する指摘は修正し負例化
- `cargo test -p ts5250-server --lib --offline --locked terminal::input::draft_tests`: 2成功（意味編集を一つのowned intentへ、未知/不正shape・重複・範囲・control文字拒否）。HTTP本文上限256KiBと欄/操作数、nativeの資源予算で有界化
- `bun test ui/test/native-auth.test.ts ui/test/native-api.test.ts`: 9成功。元Vue認証storeを現native URLへ最小接続し、認証確認失敗時に無認証へ落とさない。下書きは一回の版付き要求にまとまる。実HTTPの下書きE2Eは未実施
- `PATH=/no-node-runtime .../bun ui/build.ts`: 公式vue-tscとVite成功、273 modules。元App/ScreenGridの入力制御・通常配信先は変更していない。authの元hashと差分理由をprovenanceへ記録
- 実機・OS IME・元Vue端末の一連操作・両OS比較はT4/T5へ残す。全体の受入経路に変更なし、progress加点なし

T3独立点検はround1でmust1を修正、round2で0件。T3を完了、Vue全結線/複合欄/比較はT4/T5未完了として継続する。

## T4 進行中: native設定一覧・公開表示・タブ所有の結線
- 元systems storeの一覧部分を/api/settingsのpersonal/sharedへ結線し、認証完了順序、同名idのscope分離、古い取得応答の破棄を追加。CRUDの旧URLはまだ残っており未完了。元ConfigCardの画面は保持
- InputStatus/DisplayUpdate/Viewへ実効CCSID、Home、CA、cursor-input-only、欄word-wrap/Either/exit-readyを同じpublicationから渡す。公開fieldとの識別不一致は拒否し、非表示原値を追加しない
- 元SessionStore/workspaceへNativeTerminalClientを所有する経路を追加。旧WSフレームへ偽装せず、現API・ETag・捕捉版・一回の入力・閉鎖後応答破棄を使う。通常SBCSのnative→既存ScreenGrid propsと既存edit値→native意味編集を結線。複合欄/GUI/SysReq/終了証跡などは未完了で明示拒否
- Bun対象試験: native API6・auth3・settings2・screen3・client5が個別実行で成功。公式vue-tscとVite（278 modules）のNodeなしbuild成功。Bun native-session-liveは実HTTP/合成TCPで元のauth/systems/sessions/workspace storeから保存5250を開き、通常/非表示2欄の一括AID・単一返信・切断・logoutを確認。`python3 scripts/native-vue-client-smoke.py --server target/debug/ts5250-server --bun <Bun絶対パス>`が成功。DOM/WebView/実IMEの成功ではない
- Rust対象metadataはserver screen3試験とlocal_editor_metadata1試験が成功。server/desktopの対象build成功。既存desktop DOM_PROBEは旧web/#foundation専用で、元Vue用のWebView操作・外観検証はこれから。通常web配信先はまだ切り替えない
- 開発環境が一時load約49〜55となり、exec runtimeも2回置換された。未確定のapplyは現物を確認してから再実行し、失われたtool出力を成功へ補完しない。現在は応答回復。Bun・cargoは絶対パス、cargo jobs2、offline/lockedで変更範囲に限定している
- T4/T5は未完了。progressの受入状態を変更せず、元Vue一連操作や両OSの受入へ加点しない


### T4続行: 実WebViewと新製品の保存領域
- Linux WebKitGTK + 専用Xvfbで、元Vueの実DOMをtrusted XTest入力で操作。管理者→一般利用者の2経路で、signin・保存設定選択・元ScreenGrid入力・単一Enter返信・非表示原値保持・タブ閉鎖によるTCP EOF・logout→signinを確認。一般利用者は12→Field Exit→Enterで000012をwire上で確認。`python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop --web-root ui/dist --account-server target/debug/ts5250-server --vue --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb` exit0。合成localhostのみ、子はNode/npm/npxなしPATH。Windows/OS IME/実ホストの証拠ではない
- Xvfb不在は公式aptのxvfb/libxfont2 debをscratchへ展開して解決。製品依存へ追加せず、systemへのinstallは行っていない。clickは実測したWebKit viewport子windowの原点とDOM rectangleから行い、固定のGTKタイトル高を仮定しない。初回の中点clickとHome AIDを試験の欄頭clickへ修正、非同期設定一覧の取得とrectangle安定を待つ
- 実GUIで認証切替後のアカウントpopoverが残り次の利用者のclickを遮る問題を発見。Appでidentity切替時に同期して閉じ、同じ2利用者操作を再実行して成功。発行直後のtokenを持つcomponentもunmountする。probeは本文・入力値を出さず閉じたrole/phase/focusと幾何・boolだけ出す
- 元VueのField Exit/±算法を置き換えず、整形前後・caret・実キーを通知する小さなhookを追加。native確定は整形前のtyped draftに一度だけfinishを適用する。実編集は終了記録を破棄し、カーソル同期で同じ値を発火しただけでは記録を消さない。新しい公開版・予約・切断・logoutは記録ごと消去。満杯直後のvirtual-end completionは依然明示拒否、未完了
- `bun test`の既存native5ファイル19件成功。その後のnative-preferences3件とnative-draft3件も成功。後者の整形前選択を意図的に外す負対照で回帰試験失敗を確認し、source bytes/modeをfinallyで復元。native core draft12件成功。公式vue-tsc→ViteのNodeなしbuildが成功（278 modules）
- 取り込んだキー割当の旧版追加・訂正・version読書き、およびviewSettingsの旧値移行を削除。現在の元Vue既定割当は保持。外観/theme/skin/launcher/view/IFS並べ順/計画保存はrs5250 namespaceへ分離、旧キーfallbackなし。削除済み既定がreloadで復活せず、旧保存へ読書きしないことを試験。source adaptation hash/reasonをprovenanceへ同期
- sourceの直接読取とnativeの比較で、MF/modulusを伴う通常離脱と明示終了を区別するD5の限定変更を維持。Work chargeを走査前へ移動。T4全体は未完了のためtaskcheck/完了チェック/commitはまだ行わない。DBCS・継続・Unicode・GUI/Reset/SysReq・設定CRUDと未結線機能の扱い・OS比較は残件。progressの受入状態は変更なし


### T4続行: 認証競合修正と基本設定CRUD
- coding途中の対抗点検はshould 1（auth.tsの古いaccess完了によるlogout巻戻し）。D7の世代ガード・signin/logout順序で修正。遅い成功/遅い失敗/pending signinの負例3件を追加してauth6件成功。readAccess世代ガードを外す負対照で回帰失敗、source bytes/mode復元。正式taskcheckとして計数しない
- 元systems storeのcreate/update/deleteを現/api/settings?scopeの版付き置換へ結線。scope境界・単一書込・競合で非再送・無関係native optionの保持・認証変更で取消/古い完了破棄・子sessionがあるsystemの削除拒否。native APIの版付きPUT1試験、systems3試験追加。8ファイル合計32件成功
- 元ConfigCardのその場編集・入力/保存/取消を保持。接続先・名前・TLS/port・5250の装置/CCSIDを現在の保存契約へ結線。system既定/詳細接続/watermark/信頼設定は未結線のため選択を抑止し準備中を表示。環境検出ではなく契約上の対応範囲。プリンター/他protocol/監視の保存・操作は本T4の残件で、対応済みとは扱わない。システム既定CCSIDの選択は現在のnativeモデルに無く、セッションで指定する。旧API/保存形式をRustへ復活させない
- sourceの現行既定22キーを直接比較して一致を確認。新製品キー以外の読書き/旧版補正なし。プロベナンスを更新
- `native-vue-client-smoke.py`を旧fixtureのraw PUT注入から、元systems storeを通すfresh基本CRUDへ変更。実HTTPでsystem/sessionの作成・更新・削除、保持した設定から2回接続・通常/非表示の単一AID・切断/logoutが成功。合成TCP/HTTPのみ、DOM CRUD操作の証拠ではない
- auth修正とConfigCard変更後の公式vue-tsc/ViteのNodeなしbuild成功。同じ候補でLinux実WebViewの2役割・欄終了/000012・切断/logoutも再検証して成功。未変更workspace/OSの全量再試験はしていない
- 未完了: 複合欄（DBCS/O/E/継続/Unicode/wordwrap）、満杯直後の欄終了、native Reset/ack・SysReq・GUI操作、設定フォームの実GUI CRUD、元UIの未結線機能の扱い、Windows/必要な実機操作と外観比較、T4正式taskcheck・T5・work最終review。T4未完了のためcommit/push/受入加点は行わない


### T4訂正: Vue型検査の検出範囲
- T1〜本節より前の「vue-tscのexit0」は実行結果として記録していたが、**Vue script/templateの型検査成功という解釈は撤回**する（D8）。意図的なnever代入をVueに入れた旧入口がexit0で、当初の想定と食い違った。TS単体のエラー検出とVite build、実GUI/wire観測までを取り消すものではない
- 導入済みvue-tsc/index.jsと@volar/typescript/lib/quickstart/runTsc.jsをrootが直接確認。Nodeのfs読み込み差し替えをBunのCJS loaderが通らず、通常tscのみ動いていた。ui/typecheck.ts/cjsは公式transformTscContentで事前変換し、公式vue-tsc.runへ渡す薄い起動補助。生成入口をTypeScript lib隣に置き親で削除し、標準lib参照を維持。型検査器/テンプレートcompilerは自作しない
- 修正入口はEmulatorPaneの4、VtPaneの2箇所のclient.send型エラーを検出。未結線SysReq/host error/VTはnativeへ旧WSを送らず未対応を示すガードへ修正。`PATH=/no-node-runtime <Bun> ui/build.ts`は新入口によるscript/template検査とViteがexit0
- Vue scriptのnever代入とtemplateの未知識別子を同時に入れ、公式検査が両方検出してexit非0となる負対照が成功。source bytes/modeはfinallyで復元。旧CLIの偽陽性を新たな受入加点にはしない。checker変更後のWindowsは未検証

### T4 完了: 満杯直後終了・Reset/SysReq/GUI・複合欄・実GUI設定作成・正式taskcheck
- 満杯直後の欄終了（virtual-end completion: `completion.offset == len`）をRust `draft.rs` / `input.rs` と `ui/src/native/draft.ts` へ実装。`field_exited = true` で `erase(Eof)` を飛ばしつつ `right_adjust`/`sign` を適用、満杯DBCS Only/Either末尾SIのOperator 101誤拒否を回避
- Reset/Acknowledge・SysReq（開く→textチャンク送信→Enter、取消時Reset）・ENPTUI（grid/windows/selections/scrollbars投影と `choose` select/deselect/activate）をnative APIへ結線。未結線の監視/ホストサービス導線（`openConfigured.ts`, `LauncherPane.vue`）は旧APIへフォールバックせず `MSG_NATIVE_UNAVAILABLE` で明示抑止
- 複合欄（DBCS O/E/J/G・継続欄・Unicode・wordwrap）をRust `draft.rs`/`edit.rs::put_shift`・`input.rs`・`ui/src/native/{screen,draft,api}.ts` へ拡張。2桁グリフ分断（孤立Lead/Trail）拒否、`checked_add`、欄内埋め込み属性の明示拒否を維持
- 対象試験: `cargo test -p ts5250-tn5250 --lib datastream::input::draft` 14 passed、`cargo test -p ts5250-server --lib terminal::input::draft_tests` 2 passed、`bun test` 8ファイル34 passed、`PATH=/no-node-runtime <Bun> ui/build.ts`（公式Vue型検査＋Vite 278 modules）exit0
- 実結合: `native-vue-client-smoke.py` exit0。Linux実WebView（WebKitGTK + 専用Xvfb）`terminal-webview-smoke.py --vue` で、管理者/一般の2役割ログイン・一般利用者のConfigCard実GUI設定追加（`+ 追加`→`Extra5250`→`保存`）・5250接続・単一AID/非表示保持・`12`→Field Exit→`000012`・切断・ログアウトを確認（合成localhostのみ、Windows/OS IME/実機は未検証）
- 正式T4独立点検: round1（must4・should2）を全件修正＋回帰テスト追加・provenance同期、round2 CHECK ok / FINDINGS 0。T4完了。通常配信先 `web/` と progress 受入加点はT5へ残す

## T5: 比較・結合・配信手順・受入証拠・進捗同期
- `ui/test/native-provenance.test.ts` を追加。`provenance.json` の全追跡ファイル（160件以上）の sha256 一致、元 `styles.css`・同梱 IBM Plex Mono フォント 2 ファイルの byte 一致（`source_copy`）、`ui/dist` 生成物の HTML/CSS/font 存在と Node.js 組み込み import ゼロを機械検証（`bun test` 全9ファイル 36 pass / 1049 expect）
- `README.md` と `ui/README.md` に `ui/dist` 配信手順と確認済み範囲（Linux WebKitGTK 合成ホストの 2 役割・設定 GUI 作成・5250 接続・単一 AID・非表示保持・Field Exit 000012・切断・ログアウト）、未確認範囲（Windows・OS IME・実機・ピクセル外観比較・他プロトコル/ホストサービス）を明記
- 通常配信先 `web/` は既存受入経路（3270/VT/プリンター/Windows）保全のため本 work では切り替えず維持
- 受入進捗（`docs/migration/progress.json`）: Windows・実機・OS IME が未検証のため経路変更なし・加点なし。`python3 scripts/migration-progress.py --check`（OK 66.7% / full 50.0%）と `python3 -I scripts/tests/test_migration_progress.py`（12 tests OK）を確認
- 12月4日規約により試験追加・文書同期のみの T5 は個別 taskcheck を置かず、全タスク横断の `cross` 点検と最終 `review` で点検する
