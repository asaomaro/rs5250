# ts5250-rust — 開発規約

## 新規製品の基準

- 移行元は `../ts5250`。出発点は `c4b69ea4dd84aedf6a016b81a8656806d6867157`。移行元を変更せず、このリポジトリで作業する
- 移行元の `AGENTS.md` を原典確認・実機検証・ライセンス・認可・秘密管理・端末操作の規範として読む。Node.js／TypeScript固有の実装規約は、その言語で残す資産に適用する。Rust側の構造・ツールチェーンはdesign以降で定める
- ACSの実装と実機観測を優先する。ACSは要約で代用せず原典を開く。定数・バイト配置・手順という事実だけを持ち帰り、独占物のコードやコメントを写さない
- ACSのローカル配布物は `acs/` に配置する。`acs/IBMiAccess_v1r1.zip` の `acsbundle.jar` → `plugins/emulator/acshod2.jar` が5250原典。配布物全体をGit追跡から除外し、展開・デコンパイル成果物はリポジトリ外scratchへ置く
- 観測は複数回・別経路で確かめ、条件と未確認範囲を記す。移行元の挙動とACSが矛盾した場合は、移行元に無条件で合わせず証拠と判断を記録する
- 新規ユーザー向けのRust製品を作る。旧Node.jsの公開API・設定形式・JS値表現・TSライブラリの互換層、初回移行、自動変換を本体へ持たない。必要になったコンバータは別プログラムとして設計する（2026-11-15ユーザー指示）
- サーバー／デスクトップ／ブラウザー／CLI／VS Code／MCPの提供機能はnative契約で個別に設計する。共有する端末編集規則はRust側を所有元とし、旧TS型の互換維持を目的にしない。既存Vueの画面・操作・外観の再利用は次節に従う

## 既存Vueの再利用（2026-12-05ユーザー指示）

- Web UIは移行元 `../ts5250/packages/web-ui` の既存Vueを原則として再利用する。着手前に対象のコンポーネント・store・接続・設定・端末表示・入力制御・スタイル・関連試験を直接読み、流用できる範囲を確認する。要件の抽出だけで同等の画面や制御を一から作り直さない。
- Rust化に必要な変更は、現行Rust API・認証・状態通知への接続部分を中心に行う。既存の画面・状態管理・入力制御・操作導線・スタイル・試験を活かし、共有端末規則のRust所有と整合させる。Node版のAPI・保存形式の互換層や初回移行処理は追加しない。既存UIの再利用と旧版互換の維持を混同しない。
- 製品起動時のNode.js依存排除は、ビルド済みVue資産の配信を排除する理由にはしない。開発・ビルド時のツールと製品実行時の依存を分けて記録する。ビルド時もNode.jsを使わないという既存方針を緩める場合は、別途利用者の明示承認を得る。Node.js排除だけを根拠に、Vueの画面や制御を自作へ置き換えない。
- 再実装・UI置換が必要な場合は、既存資産を再利用できない具体的な理由、必要性、代替案、機能・操作・品質・外観・保守への影響を調査記録とdesignに示し、着手前に利用者の明示承認を得る。Rust化・新規ユーザー向け・Tauri採用の承認を、Vue置換の承認とみなさない。過去の承認は原文と対象範囲を確認し、その範囲を超えて適用しない。
- 受入時は既存Vueの機能・操作・状態遷移・外観と比較し、欠落・変更・未検証を明記する。再実装版だけのテスト成功を既存との同等性の証拠にしない。比較に必要な利用操作と画面の確認を含める。
- この規約だけを根拠に現在のRust版Webを削除・破棄しない。既存実装と採用経緯の調査結果を報告し、承認された範囲で再利用・修正を進める。

## 安全と記録

- `.env` と秘密を持つ `.env.*` は読まない。検証に必要な場合は実行プロセスへ `--env-file` 等で渡し、値を表示・複写しない。実機作業の前に移行先の `.env.verify` を読み、無ければ移行元の同ファイルを確認する。ユーザーが指定した実機設定はignore済み・本人だけが読めるローカルファイルで扱う
- 接続先・ユーザー名・装置名・資格情報・暗号文・暗号鍵・実機画面を追跡対象へ入れない。既存利用者のファイルを自動でコピーしない
- 認証・所有・信頼設定の境界はサーバー側で維持する。デスクトップへの置換を理由に認可を緩めない
- MCP stdioのstdoutはプロトコル専用。診断ログはstderrへ出す
- コメントは判断の理由を示し、関数の責務はRustでは `///`、TSではJSDocに書く。出所を付ける場合は移行元の該当条項も確認する

## aidev

- 作業は `.aidev/works/` で管理する。現在地は `.aidev/current`
- 初期workは `full × autonomous`（2026-11-14のユーザー指示）。工程はrequirements → research → design → architecture（必要に応じて）→ tasks → coding → test → review → deliver
- 承認・遷移・state更新はaidev CLI経由。ユーザーの承認を推測して記録しない
- 各実装タスクは、必要な検証・独立点検を終え、`tasks.md` と判断・点検記録を更新してからローカルコミットする。コミットの成功を確認してから次のタスクに着手する（2026-11-14のユーザー指示）
- タスクのコミット前に `aidev verify --strict` と対象差分を確認し、そのタスクの実装・検証・工程記録だけを明示的にステージする。Conventional Commits形式で、コミット本文にworkとタスクIDを記す
- 各タスクのローカルコミットは継続して許可されている。autonomous運用中にコミットごとの確認を挟まない。工程の承認・全体のtest/review/deliverはタスクのコミットと別に行う
- タスク別の履歴を保持し、ローカルコミットの成功後に、その都度GitHubの追跡先へpushする。pushの成功を確認してから次のタスクへ進む（2026-11-29ユーザー指示）
- Rust移行作業はPRを作成せず、検証済みの作業ブランチを自律的にmainへマージしてpushする。競合がある場合は内容を確認して解消し、必要な検証を行う。タスク別コミットの履歴を保持する（2026-11-29ユーザー指示）
- 個別タスクやworkの完了後も、全体の未完了タスクへ続けて進む。ユーザー確認が必要な事案が生じるか全体が完了するまで、区切りだけを理由に実行を止めない（2026-11-14のユーザー指示）。確認待ちの項目は未完了のまま保持する
- 要件確認前に製品の実装へ進まない。Tauri採用とNode.js排除は2026-11-14のユーザー指示で確定した。比較結果は記録するが、メモリ削減を採用のゲートにしない。製品起動にNodeを使わない
- この環境のCLIは `/workspaces/public_docs/docs/ClaudeCode/skills/aidev/aidev-docs/bin/aidev`。リポジトリルートから実行する。他環境では導入済みハーネスのパスへ読み替える
- 移行進捗は `docs/migration/policy.md` に従い `progress.json` から生成する。主指標は利用経路別の受入達成度、補助は完全受入率。既存14分類の各重み1とoriginの配分を保存し、実装・必要な結合検証・独立レビューが揃った経路だけ加点する。タスク件数・工数から割合を算出しない
- 各機能タスクで受入経路への影響を点検し、変更時は前回snapshotを保存して同版差・新完了・取消・残りを更新する。版跨は比較不能。`python3 scripts/migration-progress.py --write` 後に `--check` と `python3 -I scripts/tests/test_migration_progress.py` を通す。経路に変更がなければworkのtest-resultへその旨を残す
- ターン終了前に `aidev verify --strict` を実行する
- 起動確認は `cargo build --workspace`、`cargo build -p ts5250-scs --examples`、`cargo build -p ts5250-hostserver --features client --examples --offline --locked`、`cargo build -p ts5250-server --example display_session_probe --offline --locked`、`cargo build -p ts5250-tn5250 --features client,printer --example printer_session_probe --example replay_session_probe --offline --locked` 後の `aidev smoke`。workspace buildだけでは検証用exampleは生成されない。Rust単独HTTPとLinux native Tauriで既存Vueビルド資産 `ui/dist` をNode無しPATHから起動・終了する。旧Node比較資産は `reference/node-prototype/` の独立workspaceに隔離し、製品から呼ばない。GUIの検証には表示環境が必要。共有WSLgでfocusが維持できない場合はXvfbの専用X11画面を使い、条件を記録する。ホスト接続・OS IME・他OSの確認とは区別する

- TN3270の固定対向smokeには事前に `cargo build -p ts5250-tn3270 --features client --example tn3270_session_probe --offline --locked` を実行する。両OSで使用するネイティブ成果物と検証の範囲は `docs/reference/native-tn3270.md` に揃える。平文の実機検査は匿名初期画面で終了する
- VTの固定対向smokeは事前に `cargo build -p ts5250-vt --features client --example vt_session_probe --offline --locked` を実行する。両OSの手順は `docs/reference/native-vt.md`。実機では匿名初期画面で終え、アプリケーション入力とトレースを使わない。

- TN5250診断と合成再生の公開入口、固定診断の境界は `docs/reference/native-tn5250-trace.md`。合成表示と帳票を確認するsmokeを追加・変更するときは、この文書の事前ビルド手順と `.aidev/config.yml` の実行コマンドを同期する
- TN5250グリッド罫線の公開モデルと再生確認は `docs/reference/native-tn5250-grid.md`。公開画面で同一境界の隣接セルの辺を別々に保持し、文字・罫線の合成smokeは `replay_session_probe` から検査する
- TN5250拡張窓の公開モデル、制約、保存の再生確認は `docs/reference/native-tn5250-window.md`。タイトルとフッターは位置情報と既存の秘匿済みセルを使い、窓を追加したときの受信・否定応答・保存は同じ公開世代で検査する
- TN5250拡張選択欄の公開モデル、版付き入力、混成READと部分復帰は `docs/reference/native-tn5250-selection.md`。本文は秘匿済みセルを参照し、添字は取得した画面の版と一緒に使う
- TN5250の独立・付属スクロールバーの版付き操作、混成READ、全件・部分復帰は `docs/reference/native-tn5250-scrollbar.md`。ホスト位置とつまみ位置、親と付属のMDTは別の状態として扱う
- SCS native HTML smokeはsystem `/usr/bin/python3` のgi/GTK3/WebKit2 4.1とX11/Xtst・DISPLAYを使う。Waylandだけで成功したと扱わない。WindowsはWindows用workspaceとexamplesを別buildし、`scripts/scs-html-native.ps1 -BinaryRoot <Windows debug領域>` で検証する。必要手順は `docs/reference/scs-compatibility.md`
- 両OSのGUI probeは直列に実行する。`document.hasFocus` やtrusted native入力が成立しないrunをskip/passへ変えず、環境を整えて再実行する。SCSのDOM Selection/print CSS検証を、OS clipboard・実印刷/PDF・IME・アプリ結線の検証へ読み替えない

- TN5250 wireの契約試験は `cargo build -p ts5250-tn5250 --examples --offline --locked` 後に `cargo test -p ts5250-tn5250 --all-targets --offline --locked`。workspace buildだけではwire_probe/display_probeを生成しない。WindowsもWindows用成果物を同じtarget-dirで事前buildする。compiled probeのNodeなし実行はpure wire/display検証で、実socket/Session/認証/UIの合格へ読み替えない。手順は `docs/reference/tn5250-wire-compatibility.md`

- Hostserver認証コアの契約試験は `cargo build -p ts5250-hostserver --examples --offline --locked` 後に `cargo test -p ts5250-hostserver --all-targets --offline --locked`。Windowsも同じtarget-dirへWindows用exampleを事前buildする。probeは秘密本文/seed/substitute/digestを出力せず、受信側は終了codeと完全JSONを検査する。pure codec/計算を実接続・host認証/TLSの成功へ広げない。手順は `docs/reference/native-hostserver-auth-core.md`

- Native screenの単位・秘匿・Work/文字規則と再現手順は `docs/reference/native-screen-model.md`。画面試験の合格を完全PS dispatcher/Session/実IMEへ広げない。表示命令/保存/継続の対応境界とRAM-only display_probeは `docs/reference/native-display-datastream.md` を参照し、全field宣言範囲をmaskしたdigestもliveではRAM内だけに保持する。startup routeをdisplay適用成功へ数えない。Progressionと独立NavigationStateを混同せず、公開text/search/snapshotは同じspan秘匿walkerを使う

- Native hostserver clientは任意`client` feature。`cargo build -p ts5250-hostserver --features client --examples --offline --locked`後に`cargo test -p ts5250-hostserver --features client --all-targets --offline --locked`。workspaceのclient行列は`--features ts5250-hostserver/client`。default/pureにはI/O依存を強制しない。Windowsも同じfeature/target-dirへexampleを事前buildする。公開手順は`docs/reference/native-hostserver-client.md`
- `Client::prepare`は同期DNS設定/OS RNG readiness、network期限は各async APIが所有する。CAは明示入力、名前/鎖/時刻検証を無効にする入口や平文fallbackを追加しない。正常closeはlocal完了でありremote job終了ackではない。probeの全stdin型検証・出力容量予約を接続前に行う
- Sign-on日付CP1106/1107/1108は最低7byte prefix＋未知尾部（client F12/D35）。exact7やexact8へ制限せず全rangeを保持し、RawDateの明示borrow以外へ本文を出さない。尾部の意味は未確認。実機成功を省略/推測した試験で置換しない

- Native programのconsumer/probe/harness手順は`docs/reference/native-hostserver-program.md`。`hostserver_program_probe --self-check`と`pcml_native`はNode無しPATHのpure準備検査で、stdin/runtime/network/実ホスト成功を主張しない。program probeは`client` featureでexamples事前buildする。smokeの事前build変更は`.aidev/config.yml`とこの規約を同時に同期する
- `python3 -I scripts/tests/test_hostserver_program_live.py`はstdlibの合成child試験。Windowsはnative Windows Pythonで同じ試験を実行し、Windows probeをWSL Pythonのkill relayで管理しない。アプリにはPython依存を追加しない。harnessは明示env provider、同OS trusted binary、有界stdin/出力/期限/子所有、完全JSON/exitを検査し、失敗で反復や別接続cleanupを始めない
- QGY一覧の検証は `docs/reference/native-hostserver-lists.md`。既存Program probeの `--scenario lists` で既知オブジェクト、自分のプロファイルと同じ接続のジョブ、空一覧に限定する。Node無しPATHのself-checkでは入力準備だけを検査する。実機の識別子・ハンドル・明細は証跡へ出さない
- スプールの検証は `docs/reference/native-hostserver-spool.md`。Program probeの `--scenario spool` は完全修飾した認証ユーザー自身のSCSを1件だけ読み、待ちメッセージなし・EOF・閉鎖・復号を確認する。実機へ返信・削除は送らない。Node無しPATHのself-checkとPython契約は既存のProgram smokeを使う。
- IFSの検証は `docs/reference/native-hostserver-ifs.md`。Program probeの `--scenario ifs` は本人が管理する有界な検証ファイルを明示指定し、認証プロフィールのホーム属性・一覧・不在OPEN・内容CCSID・EOF・閉鎖を読み取り専用で確認する。実機記録は固定分類だけを出力する。変更は固定対向で検証する。
- DDMの検証手順は `docs/reference/native-hostserver-ddm.md`。Program probeの `--scenario ddm` は専用認証とローカル終了だけを確認する。実機の正のメンバー開閉や書込みは専用の検証対象が必要。固定対向の結果と分けて記録する。
- Databaseの検証手順は `docs/reference/native-hostserver-database.md`。同じclient examplesの事前ビルドでSQL probeを生成する。smokeにはNode無しPATHのSQL self-check、stdlib契約試験、コンパイル済みprobeを用いる合成TCP loopbackを含める。実ホストとの接続、SQL実行、GUIの結果はそれぞれ実測を記録する
- Source/Linux/Windowsの2fresh安全live、全workspace/必要examples/Node無し、Windows launcher/GUIの親統合は`.aidev/works/20261116-native-hostserver-program/integration-checklist.md`へ証拠と共に記録する。子単独の合成結果、過去snapshot、異なるjob間の値を実機成功へ補完せず、秘密/raw/実識別子/digestは記録しない


## 検証と記録を変更規模に合わせる（2026-12-04ユーザー指示）

Sodashitsu Rust化PJで見直した方針を、このRust化PJにも適用する。以下は既存の検証手順を実行する範囲と回数を定める。ACSの一次照合、秘密管理、実機・固定対向・実OSの区別、必要なexamplesの事前build、安全境界は維持する。

- tasksで変更箇所・壊れ得る利用操作・対応する既存試験を結び付ける。変更したcrate/機能を一度検証し、未変更領域の全体再試験を固定セットにしない。全workspace/全examples/両OSの一括手順は、正式な全体受入や共有経路変更など必要な範囲で使う。既存のtarget/profile/featureと成果物を再利用し、関係するexamplesだけを事前buildする。競合解消や実際の退行の疑いがあれば、その影響範囲を追加する。
- task内の確認は新規・高リスク部分に絞り、同じ候補の全ケース結合を途中・結合・正式の各段階で重複実行しない。正式な結合・起動確認にまとめる。修正後の再実行は、変更した範囲と失敗した条件に絞る。
- 負対照は、不具合修正の回帰テストが修正前に失敗することを確かめる際に行う。新機能の全ガードを意図的に外す変異試験を、一律の完了条件にしない。権限・取消・結果不明など必要な異常系は残す。
- taskcheckは重要な状態・保存・権限・所有の変更に限定する。文書・見た目・試験追加だけはcrossへまとめる。crossはtask間の契約だけ、fresh finalは最終差分と受入条件・検証証拠を点検し、同じ全面点検や試験を二重に依頼しない。独立最終レビューは省かず、修正再レビューは修正差分と影響範囲に絞る。nitだけでは差し戻さない。
- 証跡は対象HEAD、変更有無、コマンド、終了結果、必要な配布物・fixtureの識別と安全なログ参照を基本にする。同じbinary/fixtureのSHAは一度記録して参照し、通常runごとの全source/全runtime manifestや成功ログ全文の複製を作らない。負対照では変更ファイルのbytes/mode復元と同一positiveの識別、秘密を含まない失敗の証拠を残す。秘密・実機本文の記録禁止は緩めない。
- 既存の型・API・試験・fixtureを再利用し、workごとの汎用検証基盤や重複文書を新設しない。文書は差分固有の判断・AC・対象・検証範囲に絞る。移行元にない便利操作や未変更領域の堅牢化を移行の必須範囲に追加しない。workは利用者が一連の操作を完了できる単位にまとめる。
