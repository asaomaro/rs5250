# 全体統合の検証

実装HEAD 8b28050に対して全workspaceを検証した。以降のT6変更は公開手順/規約/台帳のみで、Rust sourceと製品assetsは変更していない。safe receiptはintegration-verification.json。正式test工程ではこの実行結果とACを照合する。

| 検証 | Linux | Windows MSVC |
|---|---|---|
| fmt all / workspace build | 成功 | 成功 |
| SCS/TN5250/hostserver examples事前build | 成功 | 成功 |
| workspace all-targets clippy、警告拒否 | 成功 | 成功 |
| workspace all-targets test | 474成功/0失敗/0ignored、49binary | 473成功/0失敗/0ignored、49binary |
| 同compiled testsをNode無しPATHで再実行 | 同じ474件、49binary | 同じ473件、49binary |

さらにhostserver package/examplesを両OSで空の別targetへbuildした。Rust/linker等だけのPATHでnode/npmが解決できないことを確認し、いずれもexit0だった。これはpackageのfresh build検証で、全workspaceをcold buildしたという主張ではない。

hostserver packageの50testは上のworkspace件数に含まれ、足し直さない。両OSは各自の成果物を実行し、Linux binaryをWindowsの成功へ使っていない。Node無し再実行/fixture行数/Source経路重複も追加の通常test件数に数えない。

Linuxは専用Xvfb/X11/software renderingでaidev smokeの2commandが成功した。Rust単独HTTPとTauriの5scenario（standalone/signal-exit/window-close/early-exit/missing-assets）、SCSの4case/85step/各7font候補を検査した。WebKitのdeprecated API warningは既存harnessからの警告で、各caseとstep/focus/trusted入力は成功した。raw出力はsmoke-output.txtに保存する。

Windowsのpure CLI/compiled子検証は成功した。一方、別の端末入力workのGUI再検証はScreen-saver input desktop/error5により未完了であり、本workのpure成功をその完了へ置き換えない。macOS、Rust実接続/host認証/TLS・各service業務操作、seed failure variant/日付意味は未確認のままで後続clientへ引き渡す。

本workが追加したhostserver_probeはverification専用exampleで、両OSの通常blackbox8caseが絶対path・Node無しPATH・空cwdから実起動し、3operation/exit/不正入力を検証する。新製品の起動を確認するsmokeCommandsはHTTP/Tauri/SCSの2commandを維持し、verification adapterの起動は同blackboxへ集約する。test工程のsmoke対象据置きの理由とする。
