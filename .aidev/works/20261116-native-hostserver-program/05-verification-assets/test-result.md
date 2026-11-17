# テスト結果: native program検証資産

## 正式test R1（c9ef2ef時点の歴史記録）

親統合でtarget選択欠陥が見つかり、この承認は取り消した。下記は当時のslice検証であり、現在の最終判定は末尾R2に記す。

### 実行したもの

正式testはcode HEAD `c9ef2ef`を固定する。`verification/formal-source-snapshot.json`の対象は476件。T4以降Rust本体・fixtureは変更しておらず、T5以降Python実装・試験は変更していないため、以下の最終task検証を採用する。正式工程で450件を再実行したという主張ではない。

- T4 `verification/t4-verification.json`: Linuxとnative Windowsでpure 305 passed、client 450 passed / 0 failed / 0 skipped。pureはclientに含む。450は共有unitを含むrunner実行件数であり、独立な試験定義450個という意味ではない。両OSの同じclient成果物をNode無しでも再実行し450 passed。examples/build/check/clippy/fmtも完了
- T5 `verification/t5-verification.json`: Linux Python 3.12.3とnative Windows Python 3.14.0、`-I`かつNode無しの合成harness試験20 passed / 0 failed / 0 skipped。両OS実compiled probeのreadonly/queueをowned silent loopbackへ当て、最初の失敗で反復が止まることを確認。実ホスト成功とは扱わない
- T6 `verification/t6-verification.json`: Linux workspace/scs例/client例のbuild、Windows native MSVC client例build、両OSの実main PCML/self-checkとPython20件。Linuxの新5本smokeも通過
- 正式test: 最新状態で`aidev smoke`を再実行し5本pass。下記はその生出力
- 意味ある変異はT3 22件、T4 19件、T5 24件で各行動失敗と復元後成功を記録済み。変異・再実行・OS反復・pureを重複加算しない。test承認の470件は代表Linux client450 + Python20で、正式工程の新規実行件数や全体移行の完了数ではない

## 受け入れ基準ごとの判定

親ACの当slice単独範囲を判定する。親のAC完了チェックは変更しない。

- AC1: pass（slice）— 新規native公開reference・compiled例・閉じたschema・後続入口を同期し、旧Node互換/移行入口を追加していない
- AC2: pass（slice）— readonlyとown-QTEMP queueが同一CommandClientで各consumerへ結線。合成peerで要求内容・順序・相関・host拒否・closeを検査。実機成功は親統合に留保
- AC3: pass（slice）— DataとTextの分離、部分結果、keyの無効性、getter errno、command診断codecと不在判定を正負fixture/変異で確認。実値を出力へ残さない
- AC4: pass（slice）— PCMLをruntime前compileし、program/service consumerをreadonly内とself-checkで確認。不正な全入力を接続前に拒否
- AC5: pass（slice）— 未確認作成/会話破損で再接続cleanupせず、同一jobが確認できる健全な会話のみfinallyを実行。途中deadline/相関/切断/cleanup/closeと別プロセス所有を検査。実OS送信stallは未確認
- AC6: pass（slice）— 有界入力/出力/全admission/UTF-16/重複/秘密の非露出を両OS通常試験と変異で確認。保証限界は公開referenceに明示
- AC7: pass（slice）— Linux/Windows package/compiled/Node無し・harness・最新smokeと後続手順を記録。Source/実機・全workspace最終回帰・Windows GUIは親integration-checklistへ具体的に引継ぎ、当sliceの合格で代替しない

## 失敗の証跡

この正式testラウンドでは失敗が発生していない。coding中の失敗と補正はdecisions D7/D11/D16/D18および各task verificationを参照し、正式test差戻しと混同しない。

## 起動確認（smoke）

```text
smoke: 20261116-native-hostserver-program/05-verification-assets
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-hostserver-program に刻みます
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
....................
----------------------------------------------------------------------
Ran 20 tests in 1.660s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

5本ともexit 0。WebKitのdeprecated通知は上記の通り残す。Xvfbは自分で開始したprivate processだけを終了した。新入口のPCML/self-check/harnessをsmokeCommandsへ追加済みで、通常回帰はNode/Java/ACS/liveを必要としない。

## 未検証の穴（skip / 環境不足）

- 親統合所有: Sourceのreadonly/queueとLinux/Windows各nativeの2 fresh反復、安全liveの結果・cleanup照合、全workspace feature/build/test、最終Linux Xvfb/Windows launcher GUI/SCS
- 実ホストTLS（利用者設定はplaintext）、実OS送信stall、macOS実機、IME/clipboard/実印刷/PDF/長時間操作は未確認。runner skipped=0をこれらの確認済みへ読み替えない
- Python/OSの全秘密copy消去、強制OS終了時の資源回収、private group/job外へ自力で離脱する不信childの隔離は保証しない。閉じたmetadata receipt/子停止はremote job終了ackではない
- 原典/実測の歴史的留保と現在の状態の対応は親`integration-checklist.md`を参照。親と全体移行の受け入れは別判定

## 正式test R2（fe744c9）

### 実行したもの

固定sourceは`verification/formal-source-snapshot-r2.json`の477file、全hash現在一致。親testのLinux失敗から戻ったT7はtask別local commit/独立点検/cross後に再testを開始した。

- `verification/t7-verification.json`の最終行列を採用: Linux/Windows pure305、client452 /0 failed/0 skipped、同じ452をNode無し再実行、必要examples/clippyとLinuxfmt/pure/workspace check
- native Linux/Windows Python21 /0 failed/0 skipped。10意味変異は各1試験関数の実行失敗、復元hash一致後Rust integration21/example6/Python21/fmt成功。通常試験・OS反復・pure・Node無し・変異・再確認を重複加算しない
- Source actual basic/direct定義→native pure build2fresh、Source CommandCall/QCMDEXCの2経路×2fresh。修正後native readonlyはLinux/Windows各2fresh、11step/最終同job・getter/local closeを確認。typed CLは構築/送信/CPD0031既知拒否controlであり、業務成功の確認ではない
- 正式R2でworkspace/SCS examplesを事前buildし、最新の5本smokeを再実行。承認件数473は代表Linux client452+Python21の採用値で、新473実行や独立定義473個という意味ではない

### 受け入れ基準ごとの判定

AC1〜AC7のslice範囲はpass。R1の根拠をT7差分に合わせて更新し、通常CHKOBJ成功とtyped構築/送信/特定host拒否/会話再利用を別に検査した。未知Dep/任意host失敗を成功へ緩和せず、一般library公開契約は不変。親のACチェックはまだ変更しない。

### 失敗の証跡

この正式R2ラウンドでは失敗が発生していない。原因となった親統合testの実行コマンド/完全metadata receiptは親test-result「Linux実機readonly: 型付きCL構築拒否」にそのまま残る。旧R1を現状の合格に読み替えず、D19〜D21とT7の修正/保証範囲を対にして参照する。

### 起動確認（smoke）

```text
smoke: 20261116-native-hostserver-program/05-verification-assets
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-hostserver-program に刻みます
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
Ran 21 tests in 1.634s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

### 未検証の穴（skip / 環境不足）

親統合のSource full suite/own-QTEMP、native queue各2fresh、最終全workspace feature行列/Windows launcher GUI/SCSは引続き親所有。修正後readonlyの証拠は引継げるが、別scope成功に補完しない。typed CLによる業務成功、実ホストTLS、OS送信stall、macOS、IME/OS clipboard/実印刷/PDF/長時間は未確認。runner skip0でも全surface確認済みではない。全copy消去・remote終了ack等は保証外としてR1の限界を維持する。
