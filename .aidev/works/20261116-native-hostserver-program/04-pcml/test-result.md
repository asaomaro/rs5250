# テスト結果: native PCML

## 実行したものと採用範囲

本子は親tasks T4の単独検証slice。T1〜T7を個別に検証・点検・local commitし、code HEADは665a441。正式testでは同じ固定sourceで完了したT7の両OS行列を採用し、415件を新たに実行したとは記録しない。verification/formal-source-snapshot.jsonで現sourceを固定し、T7 reference/config/exampleのhash一致と、製品/試験の未コミット差分が無いことを確認した。正式testで新たにworkspace/SCS/PCML例のbuildと専用X11 smokeを実行した。

| 検証 | Linux | Windows native MSVC |
|---|---:|---:|
| hostserver pure all-targets | 305 pass / 0 fail / 0 ignored、40 binary | 同左 |
| hostserver client all-targets | 415 pass / 0 fail / 0 ignored、41 binary | 同左 |
| 同client compiledをNode無しPATHで再実行 | 415 pass / 0 fail / 0 ignored、41成果物 | 同左 |
| pcml_native mainをNode無しで実行 | pure/client各1回、4key JSON一致、network=false | 同左 |

pureはclientに内包され、OS間/compiled再実行も重なるため合算しない。test承認passedはLinux clientの415だけを採る。両feature examples/clippy -D warnings、Linuxfmt/pure check/workspace client checkは成功。空targetへの明示example build→Node無しmainも成功。証跡はverification/t7-verification.json。

T1〜T6の原典直読/複数fresh Source観測/独自numeric oracleと変異は各task receiptへ保持する。Source返却30条件×2fresh JVMは直接parseBytesで、ProgramCall.runや実ホストではない。T5の情報損失例外はD36、raw capacityの共有admission補正はD37。T6の10変異は全てexact1の行動失敗、復元後両OS行列成功。compiler拒否と初期fixture誤りは別記し、検出数へ加えない。正式crossは指摘0、taskcheckとは別に正式reviewへ進む。

## 受け入れ基準ごとの判定

- AC1: pass（本子slice）— PCML範囲/未対応/原典・観測/情報損失例外を専用referenceとD記録へ接続。旧Node/Javaオブジェクト互換・移行・外部探索無し
- AC2: pass（本子のprogram/service consumer通常契約）— 同じ認証済み合成peerで通常counter、service prefix/API/errno、raw/typed/RCとcloseを検証。親AC2の安全native実機は子05/親統合へ留保
- AC3: pass（本子slice）— exact native値、31桁/floatbits/trim、count/length/VRM/offset/parseorder、logicalzero/RLE、atomic全出力/元raw保持を独立oracle/Source数値/行動反証で検査
- AC4: pass（単独pure/peer範囲）— grammar→compile→InputValues→prepare/返却→execute_pcmlを通常試験で結線し、未知/不正入力は送信前拒否。実機PCMLの証拠にはしない
- AC5: pass（本子slice）— 同guard/絶対期限/累積Budget、分割返信/timeout/outer取消/lateCPU/EOF、未pollと進行中の区別、cache invalidation、再送無しを反証
- AC6: pass（本子slice）— retained capacityと新allocationの先課金、反復字句/配列/参照/展開予算、消去owner/固定error/fmt、純粋feature境界を検査。全copy消去/OOM回復は保証しない
- AC7: 本子task割当外 — 両OS build/必要examples/Node無しとLinux起動を本子の証拠にする。全consumerの安全実機/親全workspace/Windows launcher/後続QGY・SQL・spoolへの最終引渡しは子05/親統合

親requirementsのcheckboxを変更せず、親全AC達成とは判定しない。

## 失敗の証跡

この正式testラウンドでは失敗が発生していない。coding中のcompiler/fixture/変異失敗と、T7の試験開始前WSL起動エラー2回/経路復旧は各receiptとdecisionsへ保存しており、正式test失敗と混同しない。採用した最終OS行列は失敗/ignoredとも0。

## 起動確認（smoke）

事前buildはcargo build --workspace、cargo build -p ts5250-scs --examples、cargo build -p ts5250-hostserver --example pcml_native --offline --lockedが全てexit0。独自に起動したXvfb :199のPIDだけを終了し、共有画面を操作しない。次は実際のaidev smoke生出力。

```text
smoke: 20261116-native-hostserver-program/04-pcml
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-hostserver-program に刻みます
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 3 本)
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())

```

## 未検証の穴（skip / 環境不足）

- 通常行列のignoredは0。native実ホストでのPCML/全consumer、安全なQTEMP作成/削除/不在確認、Source/Linux/Windowsの結合実行は子05/親統合に残す
- pure/peer/Source直接parseの成功を、host業務完了、実OS send-stall、remote取消ack/終了ack、実機TLSへ広げない
- Linux smokeは基盤画面とSCS契約であり、PCMLのHTTP/MCP/UI/保存への公開やGUI全操作、OS IME/clipboard/実印刷/PDF/長時間運転の合格ではない。Windowsの今回の起動はCLI例のみで、launcher/GUIは親統合へ残す
- macOS実機無し。同期CPUの即時preemption、caller/依存内部/allocator/OS/register全copyの消去、OOM abortの回復は保証しない
