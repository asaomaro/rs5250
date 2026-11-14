# テスト結果: 共通語彙と純粋処理

## 実行したもの
- Linux Rust 1.100.0: `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo build --workspace --locked --offline` — 全てexit0
- Linux `cargo test --workspace --locked --offline` — 19 passed / 0 failed / 0 ignored。base7、desktop1、server11
- Windows x64 MSVC Rust 1.100.0: 同じfmt/clippy/build、`cargo test --workspace --locked --offline --jobs 2 --target-dir <専用target>` — 全てexit0、18 passed / 0 failed。base7、desktop1、server10。Unix symlink試験はcfg対象外
- Linux baseのcompiled契約試験を `PATH=/no-node-runtime` の環境で直接実行 — 7 passed / 0 failed
- `cargo tree -p ts5250-base --edges normal --offline` — base自身だけ。serde_jsonはdev-dependency
- generatorの再実行とcmp — byte一致。コード集合27、識別子46、CSV31、SQL46、要約156、幅540
- 追加差分検証: CSVはseed5250で4096入力。SQLはseed5251で4096分割と7長さの28672要約。scratch runnerと原版compiled関数が一致（codingタスク点検ログに条件を記録）。通常試験からは実行しない
- 変異検証: BOMを空白から除く／孤立上位surrogateをU+FFFDに置換／certain幅をfull表に代用、の各変異で対応契約試験が失敗。各々復旧後に成功

## 受け入れ基準ごとの判定
- AC1: pass — コード集合の往復・未知拒否と標準Errorのmessage/sourceを確認
- AC2: pass — ECMAScript空白、BOM/NEL、Unicode展開、長さ境界が原版fixtureと一致
- AC3: pass — 引用/空行/BOM/改行/物理行/異常のcodeとmessageが一致
- AC4: pass — SQLとUTF-16 offset、要約unit列が一致。補助文字境界と0/負値、i64上下端も確認
- AC5: pass — 2表の独立した境界・空/先頭/補助文字の結果が一致
- AC6: pass — 出所と再採取を記録。製品libraryはI/O依存ゼロ、通常試験はfixtureを直接読む
- AC7: pass — Linux/Windows全体検証と以下の起動確認成功。親T8-1/T9-1を同期し、全base/EBCDIC/SCSと混同しない

## 失敗の証跡
このtest工程では失敗が発生していない。上記の意図的な変異は検出力の確認であり、未解決の失敗ではない。

## 起動確認（smoke）
新しいサブコマンドや製品起動入口を追加しない純粋libraryなので、smokeCommandsは既存のnative起動を維持する。

```text
smoke: 20261114-native-base-primitives
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
smoke: pass (exit 0)
```

Windowsは既存PowerShell helperとGUI smokeを実行。終了コード0。

```text
{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
```

## 未検証の穴（skip / 環境不足）
- macOSは実機なしで未確認。Windows reparse pointの網羅検証、Windows standaloneの正常Ctrl+Cはこの試験の範囲外
- 実端末、IME、印刷、保存、クリップボード、長時間運転は親の未完了タスクへ残す。本workは純粋baseだけを対象とする
- JS任意object cause／NaNや非整数長／非整形式UTF-16入力全体のFFIは対象外。要約の出力にある非整形式unitは保持している
- Vueビルド系のNode排除は未完了。通常Rust build/testおよび製品起動のNode非依存と分ける

test承認のpassed=48はLinux19+Windows18+smoke10+Windows helper1。再実行7件、境界fixture件数、build等のコマンド数を重ねて足さない。

## ラウンド2: reviewのCSVカウンター幅修正後
- Linux/Windowsでworkspace fmt、clippy（警告をerror）、offline/locked testを再実行しexit0。Linux19、Windows18テストが成功
- 修正は純粋CSVの行カウンター型だけ。既存server/desktopはこのlibraryへまだ依存せず、I/O/GUI/資産/起動入口を変更していないため、起動確認は上の両OSの成功結果を引き継ぐ
- このラウンドでも意図しないテスト失敗はない。i32を超える行数の巨大入力そのものは未実行。通常の物理行エラーfixtureは成功
- ラウンド2のpassed=37は今回再実行したRust試験だけ。先行ラウンドのsmoke/helperを再実行した件数には含めない
