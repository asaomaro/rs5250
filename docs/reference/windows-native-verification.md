# Windows nativeのbuildと検証

Linux/WSLとは別にWindows用Rust/MSVCとWebView2でbuild・実行します。repo内`web/`が静的foundationの入力で、旧Vue dist・旧repo・Node buildは不要です。新規ユーザー向け仕様と段階別結果は[fresh-install task-results](../../.aidev/works/20261115-native-fresh-install/task-results.md)を参照してください。

## Windows PowerShell

```powershell
Set-Location '<Windowsから参照できるts5250-rust root>'
cargo build --workspace --offline --locked
cargo build -p ts5250-tn5250 -p ts5250-scs -p ts5250-hostserver --examples --offline --locked
cargo test --workspace --all-targets --offline --locked
cargo clippy --workspace --all-targets --offline --locked -- -D warnings
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/windows-smoke-checks.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/windows-smoke.ps1 -BinaryRoot .\target\debug -WebRoot .\web
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/scs-html-native-checks.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/scs-html-native.ps1 -BinaryRoot .\target\debug
```

初回の依存取得は事前に必要です。`--offline`は取得済みcacheを前提とします。専用`--target-dir`を使う場合はbuild/test/examplesと全`-BinaryRoot`を同じ領域へ揃えてください。Linux用binaryをWindowsの検証へ使いません。システムPATHを変更する手順ではありません。

launcherは明示`--web-root web`で起動できます。HTTPは`/healthz`と静的配信のfoundationで、旧`/api/*`は404です。native smokeはowned childの起動・正常/早期window close・assets不足・loopback待受け終了を検査します。現在の画面はhealth・準備案内とsystem/light/dark選択であり、実端末は未結線です。

## 確認済み範囲

fresh-install T1〜T4ではWindowsのbase12・charset13・TN67・SCS19試験が成功しています。これらは段階別package件数で、全workspaceの最終合格数ではありません。

hostserver認証コアのpackage検証はWindows MSVCで50test成功、compiled test binary7本のNode無しPATH再実行も成功しています。examplesはtestと同じtarget-dirへ事前buildします。これはpure wire/認証計算の確認です。[認証コア手順](native-hostserver-auth-core.md)を参照してください。

SCSの最終GUIはWindows WebView2 DPR1.5、Linux GTK/WebKitは専用userspace Xvfb上で、各4case/85stepが成功しました。Unicode補助文字・読み替え・semantic Selection・7font候補・paint・罫線・trusted入力・focus・print CSSを検査します。[SCS手順](scs-compatibility.md)を参照してください。両OSのGUIは直列実行し、foreground/input desktopやdocument focusが成立しないrunを成功へ変更しません。

子プロセスのNodeなしPATH・秘密環境の除外、所有profile/window/processの後始末をharnessで検査します。WebView2 debuggingは検証用子のloopbackだけで、通常製品の既定にはしません。

## 履歴と未確認

[旧Windows metadata](windows-native-verification.json)は初期launcher時点の11試験等を記録した履歴で、現在のAPI・assets・件数の契約ではありません。元実装やACSの過去接続結果をRust端末の成功へ読み替えません。

実端末入力・IME・OS clipboard・紙/PDF実出力・保存・長時間運転・配布物・macOSは未確認です。fresh-install全体の最終build/native結果はworkのtest工程で別途記録します。
