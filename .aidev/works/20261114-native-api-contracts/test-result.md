# テスト結果: 公開境界の契約baseline

## 実行したもの
- Linux Rust1.100.0: workspace fmt/clippy（-D warnings）/test/buildをoffline/lockedで実行。24 passed / 0 failed / 0 ignored（base7、desktop1、server lib1 + integration15）
- Windows x64 MSVC Rust1.100.0: 同じworkspace fmt/clippy/test/buildを専用target、jobs2で実行。23 passed / 0 failed（server integration14、Unix symlink試験はcfg対象外）
- T4でcompiled server統合試験15件をPATH=/no-node-runtimeで直接実行し成功。通常試験はNode/原版を起動しない
- 原版採取の3 JSONは新しい別出力先で再実行しbyte一致。共通metadata、出所、12profile/86入口/50MCP/49WS、140例とcoverage参照を検査
- optional nullを不在と同一視する意図的変異でwitness試験が失敗し、復旧後成功。test工程の未解決失敗ではない

## 受け入れ基準ごとの判定
- AC1: pass — Hono実登録12構成と出所、入口集合86、coverageの同一集合を照合
- AC2: pass — WS両unionの閉包275 nodes、未対応0、101代入例と省略/false/nullの結果が一致
- AC3: pass — SDK50 schemas、HLLAPI dispatch/定数、package entry/TS公開名、未観測と後続担当を記録。class全APIの互換は主張しない
- AC4: pass — 原版の合成140例に基づき4 role、秘密非露出、成功/失敗/省略を確認。ホスト通信試行0
- AC5: pass — 出所と新規出力先への再採取を記録し、Rustのみの試験とNodeなしPATHの実行に成功
- AC6: pass — Linux/Windows検証と親進捗・未確認範囲を同期。実機parityや全APIの完成とはしない

## 失敗の証跡
Windows helper自体は成功したが、親の一時実行wrapperが未設定のLASTEXITCODEを0と比較しexit1になった。製品/追跡scriptの変更は不要。helperはPowerShellの成功状態で判定し直し、GUIも実行する。

```text
$ powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command <以下の一時wrapper>
$ErrorActionPreference='Continue'
$verificationRoot=Join-Path $env:LOCALAPPDATA 'ts5250-rust-verification'
& '\\wsl.localhost\Ubuntu\workspaces\ts5250-rust\scripts\windows-smoke-checks.ps1'
if ($LASTEXITCODE -ne 0) { exit 1 }
& '\\wsl.localhost\Ubuntu\workspaces\ts5250-rust\scripts\windows-smoke.ps1' -BinaryRoot (Join-Path $verificationRoot 'target\debug') -WebRoot '\\wsl.localhost\Ubuntu\workspaces\ts5250\packages\web-ui\dist'
if ($LASTEXITCODE -ne 0) { exit 1 }
{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}

exit 1
```

## 起動確認（smoke）
製品の起動入口は変更していないためsmokeCommandsは既存のまま。参照oracleは製品入口ではない。

```text
smoke: 20261114-native-api-contracts
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
smoke: pass (exit 0)
```

## 未検証の穴（skip / 環境不足）
- macOS実機なし。Windows reparse point全体とstandaloneの正常Ctrl+Cは未検証
- 実ホスト/全REST payload/全MCP実サービス/接続後HLLAPI/TS classメンバー/端末操作は親T7/T9〜T14へ残す
- JSON孤立surrogateはNodeとserde_json::Valueで受理が異なる。raw ASCII escapeの観測を保持し、本番wire表現はT13で設計する
- フロントエンドbuild/testのNode排除は未完了。製品Rust起動と通常Rust契約試験のNode非依存と区別する

Windowsは一時wrapperの判定を `if (-not $?)` へ直して実行しexit0。製品/追跡scriptは変更していない。

```text
{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
```

passed=58はLinux24+Windows23+両OS smoke10+Windows helper1。再実行/fixture件数やbuildコマンド数を重ねて足さない。failed=0は最終結果。上のwrapper誤判定は解消済み。
