# ts5250-rust

ts5250をRustへ移植し、Electron版をTauriのOS WebViewへ置き換えるプロジェクトです。**Tauri採用とNode.js依存の排除は確定方針です。** メモリ比較は採否の条件にしません。

現在は、Rust HTTPサーバーとTauriが同じRustライブラリを使い、Node.jsを起動せず既存Vueの空ランチャーを表示する基盤と、base/EBCDIC/SCSとTN5250 wireの純粋処理を実装しています。Rust端末の実接続・完全Session・GUI結線・設定保存・ホストサーバー・認証計算・MCP等の移植はこれからです。対応していないAPIは404/501を返します。

移行元は `../ts5250`、参照開始コミットは `c4b69ea4dd84aedf6a016b81a8656806d6867157` です。利用者の設定・秘密ファイルは取り込みません。

## 起動

Rust 1.100.0を使用します。LinuxのTauri開発にはGTK/WebKitGTKの開発パッケージとGUI表示環境が必要です。

**現在はビルド済みVueのdistを一時的な入力として指定します。** 以下のRustビルドと起動にNode.jsは不要です。Vueのソースからのビルド／フロントエンド試験までNode.jsを排除する工程は未完了です。

単独サーバー:

```sh
cargo run -p ts5250-server -- --web-root ../ts5250/packages/web-ui/dist
```

Tauri:

```sh
cargo run -p ts5250-desktop -- --web-root ../ts5250/packages/web-ui/dist
```

待受けは127.0.0.1、既定ポートはOS割当てです。固定する場合は `--port 3400` を指定します。サーバーは確定URLをstderrへ通知し、Ctrl+Cで終了します。Tauriはウィンドウを閉じると同一プロセスのサーバーも停止します。`--source-root`、`--data-dir`、`--node` は新しい起動経路では受理しません。

設定読取は空状態に限定しています。「システムを追加」等を操作しても、書込や接続はまだ利用できません。静的資産は信頼されたローカルのdistだけを指定してください。更新の反映には再起動が必要です。

## 検証

共通の純粋処理は `ts5250-base` にあります。共通エラー、識別子、CSV、SQL分割・要約、文字幅判定を実装し、[原版の合成契約fixture](contracts/base/README.md)と比較します。libraryの実行時依存はありません。

```sh
cargo test -p ts5250-base --offline
```

依存crateを取得済みなら、この試験にNode.jsや移行元は不要です。SQLの `SqlStatement.offset` と要約長はUTF-16単位です。`summarize_sql` / `summarize_sql_with_limit` は `Vec<u16>` を返し、切詰めで孤立surrogateが生じても保持します。表示用に置換文字を許す場合だけ、利用側で `String::from_utf16_lossy` を選択してください。

装置属性、keepalive値検証、socket診断、証跡フォント、共有ログもRustへ追加しました。[追加の契約](contracts/base-support/README.md)と[共有・文字表現の境界](docs/reference/base-support-compatibility.md)を記録しています。loggerは任意型のlive bindingsと生UTF16 messageを保持し、出力先の切替・再入を扱います。SCSは幅・空白・フォントを所有元から使います。端末・hostserverやアプリとの結線は後続に残ります。

[公開境界の契約baseline](contracts/api/README.md)には原版のHTTP登録、MCP schemas、WS宣言と合成応答を保存しています。`cargo test -p ts5250-server --offline --locked` でNodeなしに検証できます。Rustの実HTTPとの比較は初期5APIに限定し、全APIや実端末の互換性は未完了です。[範囲と後続担当](docs/reference/api-contract-coverage.md)を記録しています。

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build -p ts5250-tn5250 --examples
cargo test --workspace --all-targets
cargo build --workspace
cargo build -p ts5250-scs --examples
python3 scripts/native-smoke.py
/usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
```

上のsmokeはLinux用です。SCSのexampleはworkspace buildだけでは生成されません。aidev smokeも両buildを済ませてから実行し、既存smokeとSCS nativeを直列に検証します。子プロセスのPATHを `/no-node-runtime` に固定します。単独HTTP、初期API、Vueの実資産、nativeでの空状態表示、通常終了、window.close、起動直後の終了、資産不足の表示を検証します。GUIの無い環境では単独サーバーだけを検証できます。

```sh
python3 scripts/native-smoke.py --server-only
```

サーバーの取消は資産走査・最大64KiBの読込ごとに確認します。OSのfilesystem syscall自体の強制中断は保証しません。Windows x64でも空ランチャーの描画・終了を確認しました。macOS、Rust版の実ホスト接続、OS IME、印刷、保存、長時間運転の互換性は未確認です。

WindowsではWindows用Rust/MSVCからビルドし、PowerShellで検証します。WSLからのLinux用ビルドとは別の成果物です。

```powershell
cargo build --workspace --locked
cargo build -p ts5250-scs --examples --locked
cargo build -p ts5250-tn5250 --examples --locked
cargo test -p ts5250-tn5250 --all-targets --locked
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/windows-smoke-checks.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/windows-smoke.ps1 -BinaryRoot .\target\debug -WebRoot ..\ts5250\packages\web-ui\dist
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/scs-html-native-checks.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/scs-html-native.ps1 -BinaryRoot .\target\debug
```

Windows smokeは空設定のHTTPと実画面を使い、GUIはOSの閉じる操作またはTauriのcloseで正常終了を確認します。単独serverの停止は強制終了であり、WindowsでのCtrl+C正常終了を検証済みとは扱いません。[Windows検証記録](docs/reference/windows-native-verification.md)に、このWSL環境から使う専用Rust領域と実行方法を記しています。

## EBCDIC文字変換

`ts5250-ebcdic` はSBCS・混在/純DBCS・カタカナ表示・CCSID一覧とUTF/OEM/ShiftJISのテキスト変換を提供します。文字列APIはUTF16 unit配列を使い、Nodeなしで契約を検証できます。

```sh
cargo test -p ts5250-ebcdic --offline --locked
```

[契約と再採取](contracts/ebcdic/README.md) / [互換範囲と残り](docs/reference/ebcdic-compatibility.md)を記録しています。原版が切詰めていた303補助文字はACSの合成観測に従って保持します。これはRust端末の実ホスト接続や全ACS互換の完了ではありません。normal依存はencoding_rs、表はUnicode通知付きの生成済み数値です。

## SCSと帳票HTML

`ts5250-scs`は全ジョブSCSの復号、論理ページ/印字履歴、report-lineと自己完結HTMLを提供します。文字とHTMLはraw UTF16を保持し、通常Rust試験はNode・原版・ACSを起動しません。runtime直接依存はbase/ebcdic/ryu-jsです。

```sh
cargo test -p ts5250-scs --offline --locked
cargo build -p ts5250-scs --examples --offline --locked
target/debug/examples/scs_html_fixture /tmp/scs-main.html
```

[契約と再採取](contracts/scs/README.md) / [API・対応命令・限界・native検証手順](docs/reference/scs-compatibility.md)を記録しています。合成4ケース・84step/OSを実WebKitGTKと実Tauri/WebView2で確認しました。Linux SCS probeはsystem Pythonのgi/WebKit2 4.1とX11/Xtst・DISPLAYが必要です。GUI検証は直列実行し、focus取得失敗を合格扱いにしません。

これは全ACS書式、OS clipboard、実印刷/PDF、IME、macOS、Rustのホスト取得/プリンター/UI結線の完了ではありません。SCS workの最終工程と親T9の完了は作業記録で別に判定します。

## TN5250 wire

`ts5250-tn5250`はTelnet/GDS・装置/端末申告・startup/NVT・ENVと認証待機を提供するpure crateです。socket・時計・暗号計算をcallerが持ち、owned eventを順にdispatchします。通常依存はbase/ebcdic/ryu-jsだけで、Nodeは不要です。

```sh
cargo build -p ts5250-tn5250 --examples --offline --locked
cargo test -p ts5250-tn5250 --all-targets --offline --locked
```

exampleの事前buildが必須です。[契約と再採取](contracts/tn5250-wire/README.md) / [API・意図差・6family JSON例・Windows手順](docs/reference/tn5250-wire-compatibility.md)を記録しています。T8では両OS74試験とcompiled binary各10本のNodeなし実行を確認しました。実機受信の同一chunk再生でも応答/recordが一致しましたが、TCPは原版が担当し、Rustの直接接続・ログイン・描画は未確認です。画面/完全Session/transport/trace/プリンター/UI結線と親T10は未完了です。

## 調査と作業記録

- [サーバー基盤の要件](.aidev/works/20261114-native-server-foundation/requirements.md) / [調査](.aidev/works/20261114-native-server-foundation/research.md) / [設計](.aidev/works/20261114-native-server-foundation/design.md) / [進捗](.aidev/works/20261114-native-server-foundation/tasks.md)
- [SCSの要件](.aidev/works/20261114-native-scs/requirements.md) / [調査](.aidev/works/20261114-native-scs/research.md) / [設計](.aidev/works/20261114-native-scs/design.md) / [進捗](.aidev/works/20261114-native-scs/tasks.md)
- [移行全体の計画](.aidev/works/20261114-rust-webview-migration/tasks.md) / [判断記録](.aidev/works/20261114-rust-webview-migration/decisions.md)
- [現行Nodeサーバーの初期使用量](docs/reference/node-baseline.md) / [Electronと旧Tauri試作の比較](docs/reference/desktop-idle-comparison.md)
- [旧Node比較コード](reference/node-prototype/README.md) — 独立workspaceの履歴資料です。製品workspace・通常smokeの依存に含みません
- [開発規約](AGENTS.md)

ACS配布物の置き場は `acs/` です。`acs/IBMiAccess_v1r1.zip` の `acsbundle.jar` → `plugins/emulator/acshod2.jar` を5250原典として参照します。IBMの配布物・展開／デコンパイル成果物はコミットしません。[参照台帳](docs/reference/acs-reference.json)にはファイル名・サイズ・SHA-256だけを記録します。

この環境のaidev:

```sh
/workspaces/public_docs/docs/ClaudeCode/skills/aidev/aidev-docs/bin/aidev status
/workspaces/public_docs/docs/ClaudeCode/skills/aidev/aidev-docs/bin/aidev verify --strict
```
