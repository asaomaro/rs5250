# Windowsネイティブ検証

WSL上のLinuxビルドとは別に、Windows用Rust 1.100.0 / MSVCで実行ファイルをビルドし、Windows PowerShellからネイティブ起動した。環境と合格範囲は [metadata](windows-native-verification.json) に記録する。

## ビルドと実行

Windows PowerShellから通常のWindows用Rustで `cargo build --workspace --locked` を実行する。この環境ではユーザーの既存PATHを変更せず、専用のユーザー領域を用意した。

```powershell
$verificationRoot = Join-Path $env:LOCALAPPDATA 'ts5250-rust-verification'
$env:CARGO_HOME = Join-Path $verificationRoot 'cargo'
$env:RUSTUP_HOME = Join-Path $verificationRoot 'rustup'
Set-Location '\\wsl.localhost\Ubuntu\workspaces\ts5250-rust'
& (Join-Path $env:CARGO_HOME 'bin\cargo.exe') build --workspace --locked --jobs 2 --target-dir (Join-Path $verificationRoot 'target')
& (Join-Path $env:CARGO_HOME 'bin\cargo.exe') test --workspace --locked --target-dir (Join-Path $verificationRoot 'target')
& (Join-Path $env:CARGO_HOME 'bin\cargo.exe') clippy --workspace --all-targets --locked --target-dir (Join-Path $verificationRoot 'target') -- -D warnings
& .\scripts\windows-smoke-checks.ps1
& .\scripts\windows-smoke.ps1 -BinaryRoot (Join-Path $verificationRoot 'target\debug') -WebRoot '\\wsl.localhost\Ubuntu\workspaces\ts5250\packages\web-ui\dist'
```

上の環境変数はこのPowerShellプロセス内だけに設定する。システムPATHは書き換えない。WSLのディストリビューション名と配置場所は実環境に合わせて指定する。Windows helperは既存ビルドの明示パスを必要とするため、Linux用の既定aidev smokeへ無条件には追加していない。Windows用の検証は上記の別コマンドとして実際に実行した。

## 結果

- Windows native build: pass。初回は実行ファイルresourceの `icons/icon.ico` 不足で失敗したため、既存Electronの同一ブランド資産を追加した。bundle無効でもWindows resourceは必要だった
- Windows Rust tests: 11 passed / 0 failed。Unix用symlink試験はcfg(unix)のためWindowsではコンパイル対象外。Windowsのreparse point等を網羅的に検証したとは扱わない
- Windows clippy: pass、警告0
- helper: pass。booleanと配列／null／数値／文字列／object、event名の容れ物、引用符、開いたlistenerと閉じたlistenerを検証。配列保持の修正前には `invalid_shape_was_accepted` で失敗することを確認した
- Linux/WSLの変更後buildとRust12テスト: pass。aidev smokeの5シナリオもpass

Windows smokeの各結果:

```json
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
```

子プロセスのPATHを存在しない専用パスに固定し、資格情報の環境変数を渡さず検証した。API形状と空状態のDOMを確認し、終了後はloopbackの明示的なConnectionRefusedで待受けの閉鎖を確認する。Windowsの拒否応答待ちを1秒にするとhelperが失敗したため、timeoutを成功に戻さず有限の上限を5秒へ調整した。

## ACSと元実装の参照経路

元ts5250のサーバー／TN5250ライブラリはユーザー指定条件でサインオン・メインメニュー・サインオフに成功した（[記録](original-connection-check.json)）。ACS原典のNVT5250とCodePageをscratchで確認し、参照プローブのCCSID37とKEY_USを明示すると、ACS側もサインオンとメインメニュー表示に成功した。

最初のキー設定未指定プローブは完了を確認できなかった。この失敗だけから認証情報を不正と判断しない。キーボード種別の省略と明示を同等の比較条件として扱わない。IBMのコード・コメント・実機画面はこの記録に含めない。

## 未確認

Windowsでの実端末入力・OS IME・印刷・保存・クリップボード・長時間運転・配布物は未確認。Windows serverの正常Ctrl+C停止も今回の強制終了試験には含まれない。T5全体の完了を示すものではなく、後続のRustプロトコル／サーバー実装後に再検証する。
