# テスト結果: SQL scalarと共有数値・予算契約

## 実行したもの

製品/fixture snapshotは`23fe570`。その後の変更は工程記録だけであり、`git diff --quiet HEAD -- crates scripts web`も成功した。formal-linux.json/formal-windows.jsonを最終package行列とし、task途中の初稿・Source pure/live・変異を混ぜない。

- Linuxとnative Windows MSVC: `cargo test -p ts5250-hostserver --no-default-features --all-targets --offline --locked` — 各361 passed / 0 failed / 0 ignored、50 binaries
- 両OS: 同`--features client --all-targets` — 各508 passed / 0 failed / 0 ignored、52 binaries。pure構成を含むので361を重複加算しない
- 両OS: Cargo JSONから今回の同52成果物を収集し、Node/npm/npxが見えないPATHで直接再実行 — 各508 passed / 0 failed / 0 ignored。同caseの再実行であり追加coverageではない
- 両OS: compile-fail doc19 passed、client all-targets clippy -D warnings成功。Linuxのdoc/clippy/fmtはT6最終と完全同一の製品/fixtureを再利用、Windowsはformal stageで再実行した
- 事前build: Linux workspace、SCS examples、hostserver client examples成功。Windowsはnative MSVCの同client examplesを事前buildした。workspace全test/Windowsアプリ統合を実行したという主張ではない
- 正式smoke: owned Xvfb/X11で既存5 command pass。synthetic Python harnessは今回21件、実ホストへ接続しない。Rust単独HTTP/native Tauri初期画面・PCML/probe self-check・SCS HTMLの各既存surfaceを確認した
- 意味変異はtask別最終receiptを参照。T1=3/T2=4/T3=6/T4=6/T5=7/T6=8を各runtime失敗で検出し完全復元後の関連通常試験を再成功。Source訂正前/生存した変異は別保存し、最終合格へ加算しない
- test承認の529は代表Linux client508＋独立synthetic Python21のrunner実行件数。独立な定義529個、新規実装529件、OS/feature/replay/doc/smoke scenario/変異の合算ではない

## 受け入れ基準ごとの判定

子01の割当は親AC1/AC3/AC6の単独pure範囲。親ACの完了チェックを変更せず、SQL会話全体の合格へ拡大しない。

- AC1: pass（slice）— numeric ownerを一つにしProgram/CL/PCML/SQLから直接参照。新規native scalar/limits/raw/cell契約とunsupported境界は親F39〜F44/子D6〜D21に辿れる。旧Node API・移行・再輸出aliasを追加しない
- AC3: pass（slice）— unscaled signed scale/floatbits/decimal63、prefix byteと2byte unit、固定padding、Boolean厳密2値、ISO日時year/24時/fraction0..12、NULL/MappingError/Unsupportedの区別を独立byte oracleと両OSで検証。原典の情報欠落・緩い入力は記録して保持優先/strict拒否とする。wire metadata parser/remote LOCは次子へ留保
- AC6: pass（slice）— limits/monotonic work/retained lease、actual sparecapacity/raw typed同時保持/charged view/container、全signed indicator/checked span/owner同一性、redacted/nonClone/nonSerialize/borrow lifetime/default pure依存を通常試験・変異・型で反証した。allocator/OS/外部copyの保証外を維持する
- AC2/AC4/AC5: 対象外（兄弟02〜05と親統合）— Database実接続/SQL consumer、format/reply/fetch、LOC/stream、transaction/cancelは未実装で合格としない
- AC7: 子の両OS通常/compiled Node無し/既存surface起動確認だけを完了。新SQL probe/公開手順・native安全実機/全workspace最終統合/Windows GUIは兄弟06と親統合に引き継ぐ

## 失敗の証跡

この正式testラウンドでは失敗が発生していない。coding中に発見・訂正したSource metadata/弱いfixture/生存変異は子D6〜D20と各verificationへ保存し、正式testの差し戻しと混同しない。

## 起動確認（smoke）

新たな実行入口を作らないpure library sliceなのでsmokeCommandsへSQL未実装の行を追加しない。既存5本を現在snapshotで起動し、shell/Java/Nodeへ製品依存を足さない。下記は生出力。WebKit deprecationは実際のstderrであり、起動検証の失敗ではない。

```
smoke: 20261117-native-hostserver-database/01-scalar-contracts
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-hostserver-database に刻みます
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 5 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.532s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## 未検証の穴（skip / 環境不足）

- Rust通常runnerのignored/failedは全行列0。以下は子scope外/親への未検証事項であり、skip/passへ置換しない
- 02でmetadata→ValueDescriptor/CellDescriptorの実wire mapperとrow stride/indicatorを結線し、未知rawを安全なspanだけへ分割する。SqlCellのcolumnはzero-based、offsetはregion-relative、timestamp conversion CCSIDは明示入力
- 03でDatabase/statement/result/marker/diagnosticsを結線し、入力NULLのindicatorとnullable検査を担う。ValueDescriptor自体はNULL payload encodeを拒否する
- 04/05でremote LOC・stream・transaction/cancel/期限/cleanupを実装し、raw primitiveを遠隔操作tokenへ読み替えない
- 親統合でnative実機2fresh/別経路、全workspace最終回帰/GUIを実施する。Source F39〜F44のpure/live成功はnative SQL成功ではない。非0一般indicatorの実ホスト到来/意味は未確認
- 既存program親はnumeric所有変更後の新snapshot統合とWindows GUIが未完了。入力desktopは最後のread-only確認でscreen_saverだった。今回のWindows console通常試験やLinux起動確認をその合格へ代用しない
- TLS実機/macOS実機/OS IME/clipboard/実印刷/PDF/長時間運用は当sliceで未確認。logical accountingはallocator/RSS/OS内部や明示borrow後のcaller copyの全制御・全消去・OOM完全回復を保証しない
- D20の追加nested assertionはTask R2後の追加として分離し、正式60 review R1の独立点検で期待値[3]/[2]と親relative基点・所有/課金を直接確認して解消済み。crossをこの局所assertionの独立確認へ代用していない
