# ts5250-rust

RustとTauriのOS WebViewで、Node.jsを使わない端末製品を開発しています。**新規ユーザー向け**です。旧Node.js版のAPI・設定形式・TSライブラリとの互換層や初回移行処理は持ちません。必要なコンバータは別プログラムとして扱います。

Rust HTTPとTauriから5250・TN3270・VTの保存済み端末を開けます。5250プリンターはSCSプレビュー、HPTのファイル取得、手動の出力判断と、表示端末から関連帳票を開く操作を提供します。設定、秘密、個人状態はRustで保存します。ホストサービスのRustライブラリは認証、Command／Program／PCML、型付きSQL、QGY、spool、IFS、DTAQ、DDMを扱います。ホストサービスを製品から使う操作経路、ツール連携、配布は開発中です。 [現在の操作手順](docs/reference/native-application-authority.md) / [利用経路別の受入進捗](docs/migration/progress.md) / [作業棚卸しの履歴](.aidev/works/20261114-rust-webview-migration/progress-inventory.md)

進捗の主指標は部分受入を含む利用経路別の受入達成度、補助は分類の完全受入率です。14分類の固定分数と実装・結合検証・独立レビューの証拠で計算します。工数・納期比ではありません。 [JSON台帳](docs/migration/progress.json) / [更新規約](docs/migration/policy.md)

```sh
python3 scripts/migration-progress.py --json
python3 scripts/migration-progress.py --check
```

既存Vueの再利用作業は [ui/README.md](ui/README.md) に記録しています。BunによるNodeなしの公式Vue型検査・Viteビルド（`ui/dist`）と、5250（基本・拡張選択欄/スクロールバー/ポインター）・TN3270・VT・5250プリンター（SCS/HPT/OS印刷/EOJ確認ダイアログ）・関連プリンター切替/失敗通知・認証・設定CRUD・カスタマイズ・ホストサービス5ペインのnative結線およびLinux/Windows実WebView検証（`scripts/vue-webview-smoke.py`等）を完了し、製品・開発・配布の通常配信先を既存Vue（`ui/dist`）へ一本化しました。

```sh
# 再利用Vue（ui/dist）を配信して起動する場合
cargo run -p ts5250-server -- --web-root ui/dist
cargo run -p ts5250-desktop -- --web-root ui/dist
```

## 起動

Rust 1.100.0を使用します。LinuxのTauri開発にはGTK/WebKitGTK開発パッケージと表示環境、WindowsにはMSVCとWebView2が必要です。Web UIは既存Vue（`ui/`）をBunでNodeなしビルドした `ui/dist` を使用し、製品起動・通常ビルドともにNode.jsは不要です。

```sh
cargo run -p ts5250-server -- --web-root ui/dist
cargo run -p ts5250-desktop -- --web-root ui/dist
```

サーバーは127.0.0.1のOS割当てポートを使い、URLをstderrへ通知します。固定する場合は `--port 3400` を指定します。単独サーバーはCtrl+C、Tauriはウィンドウを閉じて終了します。静的資産は信頼されたローカルのものだけを指定し、更新後は再起動してください。

`GET /healthz` は `{ "status": "ok" }` を返します。未実装のAPIは404、旧 `/ws` 入口は501です。状態保存先が有効な起動では Streamable HTTP の `/mcp`・`/api/mcp` を提供します。旧版の空設定APIは提供しません。設定・秘密を元リポジトリから読み込む処理もありません。

接続設定や個人状態を置く場所は `--state-dir <directory>` で指定します。単独サーバーとTauriで同じ指定を使えます。保存先は静的資産の配信範囲外に置いてください。鍵の指定と保存機能の利用範囲は手順に記載しています。 [設定・秘密・状態保存](docs/reference/native-settings-state.md)

## 検証

```sh
cargo fmt --all -- --check
cargo build --workspace --locked
cargo build -p ts5250-scs -p ts5250-tn5250 -p ts5250-hostserver --examples --locked
cargo build -p ts5250-hostserver --features client --examples --locked
cargo build -p ts5250-server --example display_session_probe --locked
cargo test --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
python3 scripts/native-smoke.py
/usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
```

LinuxのSCS操作試験はsystem Pythonのgi/GTK3/WebKit2 4.1とX11/Xtstを使います。GUI試験は直列に実行してください。WSLの共有画面でフォーカスが維持できない場合は、`xvfb-run -a -s '-screen 0 1600x1000x24 -nolisten tcp' <検証コマンド>` のように専用X11画面を使います。GUIが無い場合は `python3 scripts/native-smoke.py --server-only` で単独HTTPだけを確認できます。

WindowsはWindows用に別ビルドします。

```powershell
cargo build --workspace --locked
cargo build -p ts5250-scs -p ts5250-tn5250 -p ts5250-hostserver --examples --locked
cargo build -p ts5250-hostserver --features client --examples --locked
cargo build -p ts5250-server --example display_session_probe --locked
cargo test --workspace --all-targets --locked
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/windows-smoke-checks.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/windows-smoke.ps1 -BinaryRoot .\target\debug
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/scs-html-native-checks.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/scs-html-native.ps1 -BinaryRoot .\target\debug
```

smokeは子プロセスをNode無しPATHで実行します。空の基盤画面と終了検査を、実端末接続の合格には数えません。macOS実機、OS IME、実印刷/PDF、OS clipboard、長時間運転は未確認です。

## 実装済みのライブラリ処理

| crate | 現在の仕様 | 検証範囲と手順 |
|---|---|---|
| base | SQLのUTF8 byte offset、String要約、immutableログcontextと共有sink、識別子/CSV/文字幅/診断 | [baseの境界](docs/reference/base-support-compatibility.md) |
| ebcdic | raw wire codecとString保存API、ISO8859-1の819、独立したIBM932/943数値表 | [文字コード](docs/reference/ebcdic-compatibility.md) |
| scs | String本文/HTML、char印字、意味文字対応raw、物理印字履歴/分数罫線、UTF8 byte予算 | [SCSの仕様とnative検査](docs/reference/scs-compatibility.md) |
| tn5250 | Telnet/GDS、特殊装置名、startup/NVT、ENV/認証待機、owned event。checked画面/欄、秘匿snapshot、FFT参照/検索、静的文字規則/host byte検算、GDS表示命令・message継続・DBCS/Unicode・native保存/復元、任意featureのTCP/TLS表示・プリンターセッション | [wireの境界](docs/reference/tn5250-wire-compatibility.md) / [native画面の境界](docs/reference/native-screen-model.md) / [表示datastreamとRAM検証probe](docs/reference/native-display-datastream.md) / [表示セッション](docs/reference/native-tn5250-session.md) / [プリンターセッション](docs/reference/native-tn5250-printer.md) |
| hostserver | pure認証・program値/wire/PCML、任意clientの認証付き接続・同会話command/program/service・定義/CL/queue・検証harness | [pure認証](docs/reference/native-hostserver-auth-core.md) / [native client](docs/reference/native-hostserver-client.md) / [Program](docs/reference/native-hostserver-program.md) / [Databaseと検証手順](docs/reference/native-hostserver-database.md) |

通常のCargo試験はNode・原版・ACSを起動しません。SCSの合成4ケース85操作はLinux GTK/WebKitの専用XvfbとWindows WebView2で確認済みです。これはOS印刷やアプリへのスプール結線の完了ではありません。初期native整理の検証は [当時の記録](.aidev/works/20261115-native-fresh-install/task-results.md)、現在の表示層の境界は [native datastream](docs/reference/native-display-datastream.md) を参照してください。

任意client featureは次で検証します。

```sh
cargo build -p ts5250-hostserver --features client --examples --locked
cargo build -p ts5250-server --example display_session_probe --locked
cargo test -p ts5250-hostserver --features client --all-targets --locked
cargo test -p ts5250-tn5250 --features client --all-targets --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
python3 -I scripts/tests/test_hostserver_program_live.py
/usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
/usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
```

Windowsは同じclient featureでexamplesを事前にビルドし、Windows版の実行ファイルとPythonで検証します。起動方法、環境変数、実機で実行する固定シナリオは各手順に記載しています。Pythonを使うのは検証時です。 [Program](docs/reference/native-hostserver-program.md) / [Database](docs/reference/native-hostserver-database.md)

## 開発と参照

- [全体計画](.aidev/works/20261114-rust-webview-migration/tasks.md) / [現行の新規ユーザー方針](.aidev/works/20261115-native-fresh-install/requirements.md)
- [Windowsの検証環境](docs/reference/windows-native-verification.md) / [開発規約](AGENTS.md)
- [当初Nodeの使用量](docs/reference/node-baseline.md) / [当初Electron比較](docs/reference/desktop-idle-comparison.md) は履歴資料です。現在の新製品の消費量ではありません
- `reference/` の旧Node比較ツールは調査履歴で、通常ビルドから呼びません。`contracts/` の一部の数値変換表・独立wire目標はnative試験でも使います。旧JS型や公開API全一致は製品契約にしません

原版 `../ts5250` は読取専用の調査対象です。ACS配布物はignore済みの `acs/` に置き、`acsbundle.jar` 内の `plugins/emulator/acshod2.jar` を原典として確認します。IBMのコードやコメントは写さず、展開・デコンパイル成果物をコミットしません。

タスクごとに検証・独立点検・ローカルコミットを行い、全体完成まで続けます。ローカルコミット後は、その都度GitHubへpushします。Rust移行ではPRを作成せず、検証済みの作業ブランチをmainへ自律的にマージしてpushします。この環境のaidev CLI:

```sh
/workspaces/public_docs/docs/ClaudeCode/skills/aidev/aidev-docs/bin/aidev status
/workspaces/public_docs/docs/ClaudeCode/skills/aidev/aidev-docs/bin/aidev verify --strict
```
