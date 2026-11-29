# 作業計画: 段階移行と最初の比較基盤

現在の主指標と残り受入経路は[利用経路別の受入進捗](../../../../docs/migration/progress.md)を参照。タスクのチェック率は補助指標の計算にも使用しない。以前の作業量棚卸しは[履歴](progress-inventory.md)として残す。

> 方針更新（2026-11-14、D14）: Tauri採用とNode.js排除はユーザー指示で確定。旧Nodeサイドカーと採否ゲートの記述は比較時の履歴であり、メモリ結果で後続移植を停止する判断は撤回した。最初のRustサーバー基盤は `20261114-native-server-foundation` で完了し、現在は本workの残作業へ進んでいる。


> 新規方針（2026-11-15、D34）: 旧Node互換・本体内移行を撤回。T7/T13/T14と受け入れ基準をnative製品へ更新した。完了済み項目の当時計測は履歴であり、現行API契約ではない。最新整理は `20261115-native-fresh-install`。

## 作業順序と依存関係

T1〜T4の比較基盤は参照用へ隔離し、Rust server基盤とWindowsの空画面検証（T5-1）は完了した。Tauri採用は確定している。残る契約・純粋ロジック・プロトコル・サーバーを先に移植し、その実装を使ってT5の実端末操作、T6の計測、T14の配布確認へ進む。未実装の端末でGUIの全操作を合格にしない。

T8-1/T9-1は、広いwire整理と全base/EBCDIC/SCSの完了に先行できる共通語彙・純粋ロジックの独立sliceである。これらの完了をT8/T9全体の完了とはみなさない。各sliceは追加のfull workでrequirements/research/design/tasksを確定してから実装する。

初期計画時は独立リポジトリに既存コードが無かったため、新規対象をarchitectureで示した。現在はRust serverとdesktopが存在する。後続のプロトコル／配布タスクは着手前に該当領域の追加research/designを行い、検証可能な小タスクへ分解する。ここに列挙しただけで実装可能／完了とはみなさない。

subtaskへ分割しない。外枠・契約・各プロトコルは独立して検証・着地できるseamを持つため、必要時は別workへ切り出す。現workの全体要件は残し、各成果物と未完了の対応を追跡する。

## テスト方針

- 初期Rust層: cargo fmt/clippy/test、実プロセスを使う起動・失敗・timeout・正常終了・親死亡・子死亡・既存data拒否・環境隔離の試験
- smoke: 製品のRust単独HTTPとnative TauriをNode無しPATHで起動し、healthz・新規基盤画面・所有listenerの終了を確認する。Windowsは専用の明示コマンドで検証する。旧Node比較はreference専用とする
- GUI: native WebView実体でIME/DBCS/キー/focus/印刷/保存を検証する。Chromiumの合成イベント試験だけで合格にしない
- 移植: native直接期待と、原典・実機の複数経路測定。認証3パターン、秘密の受理と露出を含める
- 上流文書・実装各タスクを独立点検する。自前差分の無い測定やテスト実行だけのタスクはtaskcheck件数へ加えない

## タスク一覧

- [x] T1: Cargo workspace・toolchainと移行対象一覧を整備する
      対象: 新規 `Cargo.toml` / `rust-toolchain.toml`、`docs/reference/migration-inventory.json`（research F1、architectureコンポーネント節）
      依存: なし
      AC: AC1, AC10
- [x] T2: GUI非依存のsidecar所有ライブラリと寿命bootstrapを実装・単体検証する
      対象: 新規 `crates/desktop-runtime` / `scripts/node-sidecar.mjs`（research A1〜A4、design起動ハンドシェイク／親死活監視）
      依存: T1
      AC: AC3, AC5, AC8
- [x] T3: 比較CLIと実起動smoke・プロセス異常系試験を実装する
      対象: 新規 `crates/desktop-probe` / `scripts/smoke.py` / `tests/`、`.aidev/config.yml`（research A3、design比較基盤CLI）
      依存: T2
      AC: AC3, AC5, AC8, AC-I1
- [x] T4: Tauri候補の外枠を追加し、同一originの既存Vueをnative engineで表示する
      対象: 新規 `crates/desktop` / `scripts/gui-smoke.py` / `tests/test_desktop.py`、共通引数の `desktop-runtime/arguments` とprobe接続、参照: 移行元 `electron/main.cjs` のcreateWindow/startServer（research A2）
      依存: T3
      AC: AC3, AC5, AC8, AC-I1
- [ ] T5: OS別の端末操作・印刷・保存とGUI寿命を検証する
      対象: 新規native試験、参照: 移行元 `ScreenGrid.vue` のcomposition処理 / `useKeymap.ts` / `PrinterPane.vue`（research A6/A7）
      依存: T5-1, T13
      AC: AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
- [x] T5-1: WSLからWindowsネイティブのRust/Tauriビルド・空画面・正常終了と実機参照の入口を検証する
      対象: 新規 `scripts/windows-smoke.ps1` / `windows-smoke-checks.ps1`、desktopのWindows icon/resource、Windows検証記録、`verification-prerequisites.md` / ユーザー指定Windows環境、先行native-server-foundationの公開入口
      依存: T4
      AC: AC3, AC5, AC8, AC11, AC-I1
- [x] T5-2: ユーザー指定条件で元のts5250の接続・サインオン・メインメニュー・サインオフを確認する
      対象: 移行元 `packages/server/dist/session-manager.js::SessionManager.open`、`docs/reference/original-connection-check.json` / ユーザーの追加検証依頼
      依存: なし
      AC: AC3, AC7, AC11
- [ ] T6: 全プロセスの反復計測と長時間運転を行い、採用済みTauriの実運用条件を記録する
      対象: 新規比較計測基盤、`docs/reference/node-baseline.md`、design計測と採用条件
      依存: T5, T6-1
      AC: AC2, AC9
- [x] T6-1: Linuxの空ランチャーでElectronとTauriの総プロセスメモリを予備比較する（採用判定はしない）
      対象: 新規 `scripts/compare-idle.py` と計測記録（design計測と採用条件）
      依存: T4
      AC: AC2, AC9
- [x] T7: 新規設定・秘密・永続状態の保存と失敗原子性を設計・実装・検証する
      対象: 新規native設定store（旧形式読込/初回移行無し）、参照: 移行元 `secret-crypto.ts` / `config-store.ts` / `macro-store.ts` / Web UIのstores（research A4/F7〜F9）
      依存: T8
      AC: AC4, AC8
      根拠: `20261118-native-settings-state`のtest-result、review、deliver。実装末尾f57a441。Linux・Windowsの正式4,734件、Linux smoke 8本、Windows起動5ケース、正式レビュー指摘0。HTTP/MCPと端末画面の操作結線は親T13。
- [x] T8: wireとTS公開APIの互換範囲を整理し、合成fixtureと契約を言語から独立させる
      対象: 新規 `contracts/`、参照: 移行元 `ws-messages.ts` / `app.ts` / `mcp-tools.ts` / `hllapi-routes.ts` / server index（research A5/F3）
      依存: T3, T5-1
      AC: AC1, AC7, AC10
      根拠: `20261114-native-api-contracts` と `docs/reference/api-contract-coverage.md`。公開境界のbaselineと後続担当を確定。全payload・classメンバー・実行互換はT7/T9〜T14へ残す
- [x] T8-1: 共通エラー・識別子・純粋テキスト処理の言語非依存fixtureを確定する
      対象: 新規 `contracts/base/`、移行元 `packages/base/src/{errors,identifier,csv-parse,split-statements,east-asian-width}.ts` / 追加の内部索引調査
      依存: T5-1
      AC: AC7, AC10, AC11
- [x] T9-1: baseの共通エラー・識別子・CSV・SQL分割・幅判定をRustで互換検証する
      対象: 新規 `crates/base`、`contracts/base/` / T8-1のfixtureと移行元の同名純粋処理
      依存: T8-1
      AC: AC7, AC10, AC11
      根拠: `20261114-native-base-primitives/test-result.md`。Linux19/Windows18テスト、両OSのnative smoke各5、base契約7が成功。全base/EBCDIC/SCSの完了ではない
- [x] T9-2: EBCDIC・純DBCS・CCSIDテキストをRustで検証する
      対象: `crates/ebcdic`、`contracts/ebcdic`、`20261114-native-ebcdic` / 原版ebcdic全体とACS文字変換の事実
      依存: T8, T9-1
      AC: AC7, AC10, AC11
      根拠: `20261114-native-ebcdic/test-result.md`。Linux39/Windows38試験、両OS native smoke各5とWindows helper成功。SCS/base残り/実端末は含めない
- [x] T9-3: 残るbase共有ログ・設定・診断をRustで検証する
      対象: `crates/base`、`contracts/base-support`、`20261114-native-base-support` / 原版baseの残るpure公開機能とACS装置属性
      依存: T9-2
      AC: AC7, AC10, AC11
      根拠: `20261114-native-base-support/test-result.md`。Linux45/Windows44試験と両OS smoke各5/Windows helper成功。アプリ監査/JS外部提供形態/SCS等は含めない
- [x] T9-4: SCS全ジョブ復号・印字履歴・自己完結帳票をRustで最終検証する
      対象: `crates/scs`、`contracts/scs`、`20261114-native-scs`、両OS共有 `scripts/scs-html-native*` / 原版SCSとACSの印字・制御の事実
      依存: T8, T9-3
      AC: AC7, AC10, AC11
      根拠: `20261114-native-scs/test-result.md` と最終review。Linux67/Windows66試験、両OS既存起動5caseと帳票4case/84step、全compiled14本/67試験のNodeなし実行、実機read-only二重取得/原版Rust3page一致・ACSremaining0。OS印刷/IME/アプリ結線/native frontend結線は含めない
- [x] T9: base・EBCDIC・SCSのRust移植を領域別に追加設計し、互換検証する
      対象: `crates/base` / `ebcdic` / `scs` と各 `contracts/`、対応するnative-base-primitives/native-base-support/native-ebcdic/native-scsの検証記録。各frontendのnative結線はT13へ残す
      依存: T8, T9-1, T9-2, T9-3, T9-4
      AC: AC7, AC10, AC11
      根拠: 各native workのtest-result/review。pure base/EBCDIC/SCSの範囲を完了し、各利用側へのnative結線はT10〜T13へ残す
- [x] T10-1: TN5250 wire・申告・起動応答・NVT変換のpure Rust領域を最終検証する
      対象: `crates/tn5250`、`contracts/tn5250-wire`、`20261114-native-tn5250-wire`、`docs/reference/tn5250-wire-compatibility.md`
      依存: T9
      AC: AC7, AC10, AC11
      根拠: `20261114-native-tn5250-wire/test-result.md` / `review.md` と実装0dfed57..9736e49、最終test a519139。pure wireの原版effective5,658＋明示補正、Linux141/Windows140試験・両OS compiled26本Nodeなし、各OS起動5/SCS4case84step・Windows helper2、匿名実機2runの原版/ACS/両Rust応答一致を確認。test集計302成功/0失敗・最終review指摘0。完全画面/Session/transport/trace/PrinterSession/UI未実装は親T10へ残す
- [x] T10-2: 新規製品のnative画面モデル・参照・静的文字規則を検証する
      対象: `crates/tn5250/src/screen`, `tests/screen_*`, `docs/reference/native-screen-model.md`, `20261115-native-screen-model`
      依存: T10-1
      AC: AC7, AC10, AC11
      根拠: 20261115-native-screen-modelのtest-result/review、実装ae910f7..96f9e6d、統合67587f9。Linux159/Windows158全体試験・各32 compiled本Nodeなし再実行、各OS起動5/SCS4case85step、Windows helper2。pure FT比較38400・進行20・検索48・byte検算1410・BMP分類を確認。完全DS/editing/READ/Session等は親T10へ残す
- [x] T10-3: native表示datastream・有界な状態適用を検証する
      対象: `crates/tn5250/src/datastream`、screenのOne/Two/Fourと保持欄、`20261115-native-display-datastream`、`docs/reference/native-display-datastream.md`
      依存: T10-2
      AC: AC7, AC10, AC11
      根拠: `20261115-native-display-datastream/test-result.md`・`review.md`、実装861a6bf..f83b613。Linux265/Windows264試験、各39 compiled本Nodeなし、各OS起動5/SCS4cases85steps、Windows helper2、actual受信2接続×両OS比較一致。正式reviewはnit1修正・未解消0。完全editing/READ返却/Session/transport/trace/PrinterSession/GUI拡張は親T10へ残す
- [x] T10-4: 標準native欄入力・完全READ返信・Sysreqを検証する
      対象: `crates/tn5250/src/datastream/input`/`reply.rs`/共有transaction・保存・投影、`20261115-native-display-input`、`docs/reference/native-display-input.md`
      依存: T10-3
      AC: AC7, AC10, AC11
      根拠: `20261115-native-display-input/test-result.md`・`review.md`・`deliver.md`、実装3f8bf56〜1713dc8/修正8e295f3・Windows回帰f45b4de。正式test R2はworkspace Linux477/Windows476各49binary（hostserver既存50を含む）、両OS49compiled Node無し、96AID各OS、actualACS/replay/native実機RAM2接続一致/gate後0、起動5/SCS4case85step両OS、正式review must1修正/R2未解消0。全11task local commitを保持。標準pure入力/READは完了し、Session/transport/完全capability応答/trace/PrinterSession/未対応拡張/新UI・実IMEは親T10へ残す
- [x] T10-5: TN5250表示セッション、直接通信路、標準入力と終了を実装・検証する
      対象: `20261118-native-tn5250-session`、`crates/tn5250/src/session/` と能力返信、`docs/reference/native-tn5250-session.md`
      依存: T10-4
      AC: AC3, AC7, AC10, AC11
      根拠: 実装2b17d81〜907bf7c。同workのtest-result/review/deliver。正式テスト延べ5,724件、Linux smoke 10、両OSで実機の匿名表示と起動時認証・標準入力・サインオフ。実機TLS、手動サインオンの成功、Tauri画面からの操作は未確認。
- [x] T10-6: プリンターセッションとSCS・ホスト変換の受信を実装し、両OSで合成検証する
      対象: `20261119-native-tn5250-printer`、`crates/tn5250/src/printer/` とSCS、`docs/reference/native-tn5250-printer.md`
      依存: T9-4, T10-5
      AC: AC3, AC7, AC10, AC11, AC-I4
      根拠: 実装0c3264e〜cc5e715。同workのtest-result/review/deliver。Linux・Windowsの正式テスト延べ5,880件、Linux smoke 11、Node.js無しの合成対向で両OSの公開入口・SCS帳票・返信を確認した。実機はT10-8に残す。
- [x] T10-7: 表示・プリンターの接続診断と合成再生を実装・検証する
      対象: `20261119-native-tn5250-trace`、`crates/tn5250/src/session/trace.rs` と `replay.rs`、`docs/reference/native-tn5250-trace.md`
      依存: T10-5, T10-6
      AC: AC7, AC10, AC11
      根拠: 実装a27a998〜db5693e。同workのtest-result/review/deliver。Linux・Windowsの正式テスト延べ5,972件、Linux smoke 12、Node.js無しで合成画面・帳票・応答と接続診断を確認。
- [ ] T10-8: 許可された実機プリンター装置で専用帳票の受信と返信を確認する
      対象: 指定実機で利用を許された装置と作業専用の帳票。既存の装置・他利用者のジョブには触れない
      依存: T10-6
      AC: AC3, AC10, AC11, AC-I4
- [x] T10-9: 拡張表示のグリッド罫線をRust画面へ実装・検証する
      対象: `20261119-native-tn5250-grid`、WDSF 0x60・0x61、独立した罫線面、消去・画面サイズ変更の寿命、公開表示
      依存: T10-3, T10-5, T10-7
      AC: AC3, AC7, AC10, AC11
      根拠: 実装60a897b〜4fe7773。同workのtest-result/review/deliver。Linux・Windowsの正式テスト延べ6,068件、Linux smoke 12、両OSでNode.js無しの文字・罫線・色と線種を確認。ACSの旧実機記録と新規合成測定を照合。
- [x] T10-10: 罫線付きのネットワーク保存・復帰と内部退避を検証する
      対象: `20261119-native-tn5250-grid-snapshot`、現行Rustの保存データ、全画面・部分領域、WECとSysReq
      依存: T10-4, T10-5, T10-9
      AC: AC3, AC7, AC10, AC11
      根拠: 実装9d82120〜34f4405。同workのtest-result/review/deliver。LinuxとWindowsの正式テスト延べ6,218件、Linux smoke 12、両OSのNode.jsなしの公開入口で合成対向を確認した。専用DSMでの罫線付き実機保存は未確認。
- [x] T10-11: TN5250の拡張窓とカーソル制約を調査・設計し、Rustへ実装する
      対象: `20261119-native-tn5250-window`。D9/51・52・59・5F、窓の順序と寿命、境界・枠・ラベル、カーソル制約、保存と復帰
      依存: T10-3, T10-5, T10-9, T10-10
      AC: AC3, AC7, AC10, AC11
      根拠: 実装e0797ef〜bb5d11e。同workのtest-result/review/deliver。両OSの正式テスト延べ6,356件、Linux smoke 12、Node.jsなしの公開入口と合成対向を確認した。専用DSMでの実機窓は未確認。
- [x] T10-12: 拡張選択欄を調査・設計し、Rustへ実装する
      対象: `20261119-native-tn5250-selection`。D9/50・58、選択肢・メニューバー・プッシュボタン・付属スクロールバー、入力、混成READ、保存と復帰
      依存: T10-4, T10-5, T10-11
      AC: AC3, AC7, AC10, AC11
      根拠: 実装914b3a2〜51fc5b5。同workのtest-result、review、deliver。両OSの正式テスト延べ6,536件、Linux smoke 12、Node.jsなしの公開入口と合成対向を確認した。専用DSMでの実機選択欄は未確認。
- [x] T10-13: TN5250の独立スクロールバーと付属・独立のドラッグ操作を調査・設計し、Rustへ実装する
      対象: `20261119-native-tn5250-scrollbar`。独立バーの定義・除去・公開範囲、矢印・ページ・つまみ、AID・READ・保存、付属バーのクリックとドラッグ
      依存: T10-4, T10-5, T10-12
      AC: AC3, AC7, AC10, AC11
      根拠: 実装df304c8〜52c81d8。同workのtest-result、review、deliver。両OSの正式テスト延べ6,650件、Linux smoke 12、Node.jsなしの再生と公開TCPを確認した。専用DSMとネイティブGUIの実ポインターは未確認。
- [x] T10-14: TN5250の拡張データの書き込みと能力申告をACSで照合する
      対象: D9/54の通常欄EBCDICとUnicode、D9/70・72の能力照合、公開TCP、関連WDSFと申告の未実装範囲を確定
      依存: T10-4, T10-5, T10-11, T10-12, T10-13
      AC: AC3, AC7, AC10, AC11
      根拠: `20261119-native-tn5250-device-capabilities` の実装ed38bb1〜cbccfd2。正式テスト延べ6,698件、Linux smoke 12、標準PUB400接続2件、両OSで公開TCPとNode.jsなしを確認。専用DSMは未確認。
- [x] T10-15: TN5250の継続欄と語送り欄を調査・設計し、Rustへ実装する
      対象: FCW 0x86と0x8680、標準・DBCS継続の鎖、カーソル・READ・MDT・消去・編集・保存、D9/54の区間境界と語送り
      依存: T10-15-1, T10-15-2, T10-15-3
      AC: AC3, AC7, AC10, AC11
      根拠: `20261119-native-tn5250-device-capabilities` のF4・F5・F8。継続欄の定義・入力とREAD、D9/54の使用経路を一緒に検証する。
- [x] T10-15-1: 継続欄の定義とホスト入出力・保存を実装する
      対象: FCWの区間、READとMDT、D9/54のEBCDIC、保存・復帰とSysReq、公開TCPと再生
      依存: T10-4, T10-5, T10-14
      AC: AC3, AC7, AC10, AC11
      根拠: `20261119-native-tn5250-continued-format` の実装a7bd8d9〜1c95f54。正式試験延べ6,758件、Linuxの起動確認12本、両OSで公開TCPとNode.jsなしの再生。
- [x] T10-15-2: 継続欄のキー操作・カーソル・編集を実装する
      対象: 区間間の移動、SBCS・DBCSの入力と消去、MDT・AID、公開セッション
      依存: T10-15-1
      AC: AC3, AC7, AC10, AC11
      根拠: `20261119-native-tn5250-continued-input` の実装02e30dd〜2c77fdc。正式試験延べ6,848件、Linuxの起動確認12本、両OSで公開TCPとNode.jsなしの再生。
- [x] T10-15-3: 語送りとUnicodeを組み合わせた継続欄を実装する
      対象: FCW 0x8680、語送り入力、複合Unicode欄の定義と入出力、保存・能力申告の根拠
      依存: T10-15-2
      AC: AC3, AC7, AC10, AC11
      根拠: `20261119-native-tn5250-wrap-and-unicode` の実装0805251〜7ed36f3。正式試験延べ7,010件、Linuxの起動確認12本、両OSで語送りとUnicodeの公開TCP・Node.jsなしの再生。専用DSMでの実機発行は未確認。D9/70の能力申告はT10-18で検証する。
- [x] T10-16: TN5250のプログラマブルマウスを調査・設計し、Rustへ実装する
      対象: D9/55の定義と解除、描画・位置・同版操作、ジェスチャーとAID、保存・復帰、閉じた入力と画面操作
      依存: T10-11, T10-12, T10-13, T10-14
      AC: AC3, AC7, AC10, AC11
      根拠: `20261119-native-tn5250-programmable-mouse` の実装2e73d67〜ab15ecc。正式試験延べ7,178件、Linuxの起動確認12本、両OSで公開TCPとNode.jsなしの再生。PUB400の専用DSMとmacOS実機は未確認。D9/70とTauri入力はT10-18。
- [x] T10-17: 拡張UIの能力に含まれる画面印刷と残る制御を調査・実装する
      対象: 画面印刷と拡張属性、ウィンドウ内エラー、各種FCWのうちD9/70の申告に必要な未実装、ホストからの公開経路
      依存: T10-4, T10-7, T10-11, T10-13, T10-14, T10-15
      AC: AC3, AC7, AC10, AC11
      根拠: `20261119-native-tn5250-screen-controls` の実装d47383a〜e314b4b。正式試験延べ7,286件、Linuxの起動確認12本、両OSで公開TCPとNode.jsなしの再生。PUB400の専用DSMとmacOS実機は未確認。D9/70とTauri入力はT10-18。
- [x] T10-18: 提供機能に応じたD9/70の拡張能力を申告し、公開端末で検証する
      対象: 各能力の前提、D9/70の拡張グループ・CCSID・寸法、Tauriの端末プロファイルと実画面入力、ホストの申告後の描画経路
      依存: T10-14, T10-15, T10-16, T10-17
      AC: AC3, AC7, AC10, AC11
      根拠: `20261119-native-tn5250-webview-capabilities` の実装1001805〜48c6b0d。正式試験延べ7,304件、Linuxの起動確認12本、両OSで実WebViewからホストへの試験各6回。PUB400の専用DSM、macOS実機、日本語IMEのOS入力は未確認。
- [ ] T10: ACS原典と実機測定に基づきTN5250全領域を追加設計・実装・検証する
      対象: 標準表示・公開セッション・プリンター基盤・診断と合成再生、罫線・保存・拡張窓・選択欄・バーまで完了。T10-8は実機プリンター、T10-14は通常欄への拡張書き込みと能力の照合、T10-15〜18は能力を申告する前提と端末への結線（移行元 `packages/tn5250`）
      依存: T9, T10-1, T10-2, T10-3, T10-4, T10-5, T10-6, T10-7, T10-8, T10-9, T10-10, T10-11, T10-12, T10-13, T10-14, T10-15, T10-16, T10-17, T10-18
      AC: AC3, AC7, AC10, AC11, AC-I2, AC-I3, AC-I5
- [ ] T11: hostserverの各サービスを追加設計し、Rustで契約・認可・実機互換を検証する
      対象: `20261116-native-hostserver` が全体境界/原典/機能台帳を所有し、同work T2–T11の独立full work群で詳細設計・実装、T12で統合する。T11は全service完了まで未チェック
      進捗: 一般frame/認証/各service境界を調査、ACS同梱による8serviceの接続のみ2反復確認。Rust実client/業務操作/TLSの合格ではない。アプリ認可はT13へ結線
      依存: T9
      AC: AC7, AC8, AC11
- [x] T12: TN3270・VTをそれぞれ追加設計し、Rustで既存契約を検証する
      対象: TN3270は `20261120-native-tn3270` の9タスクをローカルで完了。正式試験延べ2,450件、smoke 14本、両OSで匿名の実機初期画面各2回、正式再点検で未解決0件。VTは `20261120-native-vt` の9タスクを完了し、`b246b8c` の正式試験延べ2,588件、smoke 16本、両OSの匿名初期画面各2回、正式再点検の未解決0件を確認した。両端末のWebView/サーバー結線はT13で扱う（移行元 `packages/tn3270` / `packages/vt`）。
      依存: T8
      AC: AC3, AC7, AC11
- [ ] T13: GUI非依存のRustサーバーと全提供形態をnative APIで接続し、認可・秘密・MCP等を検証する
      対象: 新規Rust server、参照: 移行元 `packages/server` / `packages/cli` / `packages/terminal` / `vscode-extension` / `crates/hllapi`（research F3/F4）
      進捗: `20261120-native-application-authority` でアカウント認証、ローカルHTTPの信頼境界、設定の保存範囲・競合、TN5250の所有・失効、認証付きWebViewを実装した。正式試験は延べ4,370件、Linux起動確認17本、両OSで認証付き各2反復と既存ローカル標準・拡張各2反復。続く `20261120-native-multiprotocol-webview` でTN3270とVTを同じ所有・枠・失効の経路からWebViewへ結んだ。正式試験は延べ4,416件、Linux起動確認18本。両OSで管理者・一般利用者のWebViewを各2反復、匿名実機を各プロトコル2反復確認した。`20261120-native-printer-application` で手動プリンターの保存設定、接続と帳票の所有、SCSプレビュー、HPTのファイル取得、認可付きの出力判断を実装した。子タスク6件中5件が完了し、Linuxの印刷取消・両OSのファイル保存を実測済み。Windowsの印刷取消は通常デスクトップでの検証待ち。後続はプリンターの自動出力・表示との関連付け、ホストサービス、CLI・MCP・VS Code・HLLAPIの製品接続。
      関連付けは `20261120-native-printer-association` の8タスクを完了し、`583a697`〜`71e0e41` の実装を正式レビューした。両OSの実WebViewで帳票・入力復帰・ログアウト、Windowsで別Grantへ切り替えた際の帳票消去と主表示の維持を確認。専用プリンターでの実機確認はT10-8。
      依存: T7, T10, T11, T12
      AC: AC3, AC5, AC7, AC8, AC10
- [ ] T14: OS/CPU別配布・ランタイム・新規インストール・新製品データ保全を検証し、配布の受け入れ結果を記録する
      対象: 未特定（Tauri選定と各OSで追加設計する。参照: 移行元electron/package.json / prepare-app.mjs、design計測と採用条件）
      依存: T13, T5, T6
      AC: AC2, AC3, AC4, AC5, AC6, AC9, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5

## リスク / 留意点

T1〜T3を終えてもGUIもRustサーバーも完成していない。未完了タスクを残し、移行全体のcoding/test/deliverを承認しない。GUI開発パッケージ、ACS配置、実機識別子、Windows/macOSの検証前提は別途確認する。テスト未実行のOSを対応済みとしない。
