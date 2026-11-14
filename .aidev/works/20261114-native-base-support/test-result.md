# テスト結果: base共有ログ・設定・診断

## 実行したもの
- Linux Rust1.100.0: `cargo fmt --all --check`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked`、`cargo build --workspace --offline --locked` — 全exit0。45 passed / 0 failed / 0 ignored（base13、ebcdic15、desktop1、server lib1+integration15）
- Windows x64 MSVC Rust1.100.0: 専用Cargo/Rustup cache/target、jobs2で同じfmt/clippy/test/buildをoffline/locked実行 — 全exit0。44 passed / 0 failed / 0 ignored。Unix symlink試験1件はcfg対象外
- baseのcompiled test実体4本をCargo JSONから取得して `PATH=/no-node-runtime` で直接実行 — 合計13 passed。loggerの子probeも同じPATHで成功。Node/原版は起動しない
- `cargo tree -p ts5250-base --edges normal --offline --locked` — base単独、runtime依存0
- T1の作者2snapshotとrootの新規再採取がbyte一致。31出所指紋、device48、identity14、font7/index12、socket126（Rust119）、TCP100（Rust75）、logger52操作/70events/結果と同期再入2を検査。JS専用値はRust実行互換へ加算しない
- rootがACS CodePageと別ECLSession/NVT5250の2経路を実行。37/273/930EX/930Katakana/939/1399の装置属性が一致、1399 raw65535→NVT32000を確認。実host通信は行っていない
- loggerは全level/enable/factory回数/live bindings/生UTF16を契約比較。任意非Clone型/Arc identityと共有変更、factory/method再入、旧factory/旧binding Dropの実発火、thread切替/開始済みcallの完了、全level/queryのfactory/backend panic後の回復、private poison回復を検証
- 変異: T2のalias誤統合/font casefold、T3のcount128許可/message lossy、T4のfactory生成時固定/live mapコピー/raw lossyをassertで検出。T4のguard内factory/binding Dropは各8秒で親がtimeout失敗しkill/wait。全て復旧後にbase13と全体試験成功
- タスク横断独立点検0件。coverageはAC6/6、design6/6、tasks6/6、gap0

## 受け入れ基準ごとの判定
- AC1: pass — 全装置値/変種/未知をfixture比較し、ACS合成2経路とlegacy alias未確認を記録
- AC2: pass — TCP数値の既定/境界/非finite/拒否優先とエラー全文、socket既知未知とraw UTF16を比較
- AC3: pass — 単一factory、取得済みchild/LOGと切替/reset、全level/query/live任意値、再入/Drop/thread/panic/poisonを検証。実ライブラリ間結線は後続
- AC4: pass — 全候補id/label/stack/順序と未知既定を比較
- AC5: pass — 再採取/出所/保存値を確認し、旧base7と追加6をRust-onlyとNodeなしPATHで実行
- AC6: pass — 両OSのworkspaceと既存native起動を確認。親T9-3を完了しSCS等は未完了へ維持

## 失敗の証跡
このtestラウンドでは失敗が発生していない。上記coding中の意図的変異は復旧済みで、未解決の失敗ではない。

## 起動確認（smoke）
pure libraryの追加で新規CLI/オプションを増やしていないためsmokeCommandsは既存のまま。空ランチャー基盤の回帰であり、端末/監査への実結線を確認したものではない。

```text
smoke: 20261114-native-base-support
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
smoke: pass (exit 0)
```

Windows helper/native smokeもexit0。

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
- legacy5026/5035/931の有効ACS UI設定、全装置属性/実ホスト、実フォント導入は未確認
- JS identity/任意container/プロパティ/外部提供形態/FFIは親T13。アプリ監査実装、実socketへの設定適用、SCS/端末/hostserverへの結線、フロントエンドbuild/testまでのNode排除は後続

passed=100はLinux45+Windows44+両OS smoke10+Windows helper1。compiled baseの再実行13、fixture行数、子probeを重ねて加算しない。
