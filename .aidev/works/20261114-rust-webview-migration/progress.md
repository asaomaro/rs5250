# 進捗と検証の範囲

## 比較試作時の記録（下の更新欄が現在地）

- full × autonomous。requirements/research/design/architecture/tasksを記録し、codingを進行中
- T1: workspace/toolchainと現行11パッケージのmanifest一覧を整備
- T2: GUI非依存のsidecar所有ライブラリとstdin寿命bootstrapを実装
- T3: 比較CLIと実プロセス試験・実Node/Vueの起動smokeを実装
- T4以降は未完了。移行全体のcoding/test/review/deliverを承認していない

## 検証結果

- Rust単体／統合: 5テスト合格。空データ隔離、既存データ拒否、移行元内の書込み拒否、起動失敗・不正health・timeout・ログ上限時の子回収
- Python実プロセス／補助関数: 9テスト合格。親SIGKILL、子SIGKILL、起動中取消、SIGTERMを無視する子の強制終了、環境隔離、例外本文非露出、HTTP全体期限、不正CLI、未対応Windowsで観測用シグナルを送らないこと
- 実際の移行元Node/Vueによるsmokeを直接実行とaidev smokeで確認。空設定、health、HTML配信、子終了を確認し、ホストへは接続していない
- cargo fmt/clippyとnode構文確認は最終状態で通過。aidev verify --strictも通過。全体の製品完成ではなく、T1〜T3の範囲の検証結果
- 変異検証: 不正healthを専用エラーへ分類する処理を外すとRustの対象テストが失敗。復元後は合格
- 変異検証: Windows未対応ガードを外すとPythonの対象テストが失敗。復元後は合格。実Windows上の成功を示す試験ではない

独立点検は上流各文書とT1/T2/T3に実施。指摘と対応は `design-check.md` / `requirements-check.md` / `review.md`、回数と時刻は `metrics.yml`。正式な全体review通過ではない。

## 当時の前提不足（後続調査で更新）

1. T4のLinux GUIビルド: `pkg-config`とGTK/WebKit開発用パッケージが未導入。sudoはpassword requiredで、主エージェントからは導入できないためユーザーへ非同期で確認済み。Rustのみの開発はユーザー領域のtoolchainで実施できた
2. TN5250のプロトコル移植前: 規定位置のACSアーカイブと `.env.verify` が無い。別の配置／接続環境は未確認。秘密の.envは読み出していない
3. OS別のGUI操作・配布: Windows/macOSは未検証。LinuxでのCLI成功を他OSやnative WebViewでの操作成功へ広げない

UbuntuでのGUI開発依存の導入例（Tauri公式の前提条件にpkg-configを加えたもの）:

```sh
sudo apt update
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

未検証: WebView画面、OS IME／DBCS／Fキー／focus／印刷／保存、ホスト往復、既存利用者データ移行、Node同梱、Rustサーバー、全プロセス比較と採用判定、長時間運転。


## 2026-11-14 更新: Tauri確定・Rustサーバー基盤

- ユーザーの明示指示（D14）によりTauri採用とNode.js排除は確定。メモリ比較は採用ゲートにしない
- T4のnative Vue描画と終了管理は完了した。GUI開発パッケージはユーザー導入済みで、LinuxのWebKitGTK 2.52.6 / GTK 3.24.41で実画面を確認済み。「GUI依存未導入」「WebView未検証」という上の当時の状態は解消した
- T6-1の空ランチャー比較はdev/release各条件で実施済み。releaseの総PSS中央値はElectron 412.79 MiB、旧NodeサイドカーTauri 624.35 MiB。条件・限界は docs/reference/desktop-idle-comparison.md。新しいRustサーバーの性能値ではない
- ACS本体ZIPとAP/HLLAPI配布物は移行先acs/に存在する。原典jarをscratchで開き、fingerprintはdocs/reference/acs-reference.jsonへ記録した。ACS不在という上の当時の判断は撤回する。.env.verifyの所在と実機検証は未確認のまま
- 独立work `20261114-native-server-foundation` で、Rust単独HTTPと同一プロセスTauri接続を実装した。Nodeを呼べないPATHで初期3API・Vue資産・空状態描画・通常終了・window.close・早期終了・資産不足を確認。Rust12テスト、fmt/clippy通過（coding内の検証）
- 比較試作はreference/node-prototype/の独立workspaceへ隔離。製品workspaceはserverとdesktopだけで、Nodeサイドカーへ依存しない
- この更新は全移行のcoding/test/review/deliverを承認するものではない。TN5250等のプロトコル、設定移行・認証・各フロント・配布、OS IME・印刷・保存・他OS・長時間運転が残る。Vueビルド工程までのNode排除も未完了

## 2026-11-14 追加更新: Windowsと実機参照

- T5-2: ユーザー指定条件で元のts5250のSessionManagerによる接続・サインオン・Main Menu・サインオフを確認し、`bd6a998` へコミット済み。秘密や実機画面は追跡していない
- T5-1: WSLからWindowsネイティブのRust/MSVC buildとRust11テスト・clippy、PowerShell helper、実画面5シナリオが合格。Linux側のbuild・Rust12テスト・smoke5シナリオも合格。Windows用iconの不足を直した。追加探索はこの既存Windows assetの確認1件
- Windowsは必須と確定、macOSは実機未提供のため未検証候補として保持する。Linuxでの成功をWindowsの代替としていない
- 移行先のignore済み.env.verifyとmode600の秘密設定を準備し、「識別子ファイルの所在が無い」という前提不足を解消した。実際の作業ライブラリや既存装置名は未確定で、推測していない
- ACSのKEY_US未指定プローブは完了せず、指定を明示したプローブは成功した。原典のNVT5250/CodePageと元版・ACSの別経路で確認し、認証情報に問題があるという仮説を撤回した（D19/D20）
- Windows単独serverの停止は今回強制停止だけ。OS IME・実端末操作・印刷／保存・長時間運転・配布はT5/T6/T14へ残る。T5-1/T5-2の完了を移行全体の承認と扱わない

## 現在地: 新規利用者向けnative整理完了（2026-11-15）
`20261115-native-fresh-install`（task commits b678883/d8871d9/c0aced8/f54d0e6/c4290ed/ae832f8）で旧Node API/JS値/旧glyph/旧Vue bootstrap・dist依存と旧screen契約を撤去。Linux125/Windows124、compiled各26本Nodeなし、両OS起動5/SCS4case85step、最終review0。詳細は同work test-result/walkthrough。

旧データ移行は本体要件から外し、必要時の別converterへ変更。旧screen-primitivesは中止、新native screen設計へ続く。親T10の完全画面/datastream/Session/transport/trace/printer、T7新規保存/T11hostserver/T12他端末/T13各提供形態/T5実操作/T6運用計測/T14配布は未完了。全体coding/test/deliverは承認しない。
