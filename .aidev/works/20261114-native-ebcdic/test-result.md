# テスト結果: EBCDICとCCSIDテキスト

## 実行したもの
- Linux Rust1.100.0: `cargo fmt --all --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline`、`cargo build --workspace --locked --offline` — 全exit0、39 passed / 0 failed / 0 ignored（base7、ebcdic15、desktop1、server lib1+integration15）
- Windows x64 MSVC Rust1.100.0: 新規依存を `cargo fetch --locked --target x86_64-pc-windows-msvc` で専用cacheへ取得後、同じfmt/clippy/test/buildをoffline/locked、jobs2/専用targetで実行 — 全exit0、38 passed / 0 failed（Unix symlink試験はcfg対象外）
- Linuxのcompiled ebcdic契約試験を `PATH=/no-node-runtime` で直接実行 — 15 passed / 0 failed。通常試験はNode/原版を起動しない
- oracleとPython表生成を別の新規snapshotへrootも再実行し、baselineとfixtures全byte/26bin/metadata/通知が一致。作者の2snapshotも一致
- rootが別Python解析で5UCM全mapを原版と照合し、26binの全hash/layout/昇順unique/全mapを別に照合。OEMはUnicode一次表437/850の全256、1252定義251も一致（未定義5はcontrol保持）
- 契約はDBCS327680pair、encode91444CP、全SBCS/OEM byte、ShiftJIS131072pair、text999decode/1539encode、303補助文字の3codec経路等を含む
- ACS合成core: CodePage1399/JIS2004と別converterの303/303が完全code pointで一致。記録はacs-evidence.json/acs-probe.md。ホスト接続や全設定の測定ではない
- ShiftJISのraw encoding_rsとの差1520/65536を確認してD6補正を採用。補正後65536/65536、追加4096列(seed5252)でも差0
- 変異: T2補助文字切詰め、T3の6種（300encode/補助文字/shift解釈/元表補正漏れ/latin表/単unit完全一致）、T4の3種（ICU制御/NEL tie/UTF16 fatal）を検出。各復旧後に全契約成功
- `cargo tree -p ts5250-ebcdic --edges normal --offline --locked` — direct依存encoding_rs0.8.44、推移依存cfg-if/core_detect/multiversion_no_op(proc-macro)/scopeguard/simdutf8。I/OやNodeを持たず、serde_jsonはdevのみ

## 受け入れ基準ごとの判定
- AC1: pass — factory/alias/未知拒否とSBCS全byte・全encode対象・置換を原版と比較
- AC2: pass — 混在/純DBCS全pair、shift/odd/置換/300差分と共有元不変を検査。303件の旧切詰めを残して完全対への差を明示
- AC3: pass — katakana全byte/8字完全一致、catalog13、CCSID capability、fatal/BOM/NEL/UTF16生unit、OEM/819/ShiftJISを比較
- AC4: pass — ACS原典と合成2経路、Unicode/JTOpenの一次資料、通知と未対応25行を記録。独占物の表現は取り込まない
- AC5: pass — 新規先への再採取と出所/819入力を検査し、通常Rust試験とNodeなしPATH実行に成功
- AC6: pass — 両OSのworkspaceと既存native起動成功。親T9-2を更新し、base残り/SCS/実端末/配布等を未完了に維持

## 失敗の証跡
このtest工程では失敗が発生していない。coding/researchの意図的変異とraw候補の互換差は上記に分けて記録し、未解決のテスト失敗とはしない。

## 起動確認（smoke）
新しい製品コマンド/オプションは追加せず、pure crateを追加するworkなのでsmokeCommandsは既存のまま。以下は空ランチャー基盤の回帰確認であり、ebcdicを実端末へ結線した試験ではない。

```text
smoke: 20261114-native-ebcdic
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
smoke: pass (exit 0)
```

Windows helperとnative smokeも終了コード0。

```text
{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
```

## 未検証の穴（skip / 環境不足）
- macOS実機なし。Windows reparse point網羅、standalone正常Ctrl+Cは未検証
- UCM1399の25合成行、JIS2004無効等のACS全設定、実画面parserの不正shift回復、実ホスト/画面編集/IME/印刷/保存は未検証
- TS class/table APIの外部提供形態やFFI、base残り、SCS、フロントエンドbuild/testまで含むNode排除は後続。親T9全体は未完了
- encoding_rsの推移依存通知と全配布物のライセンス確認は親T14でも扱う

passed=88はLinux39+Windows38+両OS smoke10+Windows helper1。再実行15やfixture件数、build数を重ねて加算しない。
