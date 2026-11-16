# テスト結果: pure program基礎

## 実行したもの

正式testはcodeが変わっていない既実行行列を採用し、同じ全unitを再実行して件数を増やさない。commit `a2eb00b` の現物と119 source/assetsのSHAを照合し一致、共有ebcdic/contractsもT6 commit `45ca8b7` から差分無し。外部のtracked include fixtureもsnapshotへ含めた（verification/formal-source-snapshot.json）。

- Linux/Windows各 `cargo test -p ts5250-hostserver --all-targets --offline --locked`: 105 passed / 0 failed / 0 ignored（最終T5）
- Linux/Windows各同package `--features client`: 149 passed / 0 failed / 0 ignored（pure105とは重複する構成）
- Linux/Windows各 `cargo test -p ts5250-ebcdic --all-targets --offline --locked`: 26 passed / 0 failed / 0 ignored（T6、現物同一）
- hostserver pure17 binaryのNode無し再実行105件、ebcdic5 binaryのNode無し再実行26件は各OSとも成功。同じtestの再実行であり件数へ加算しない
- Linux fmt/clippy/workspace client型検査、Windows native MSVC clippyが成功。個別証拠はverification/t5-linux/t5-windows、共有範囲はt6-linux/t6-windows
- T1/T6/T2/T3/T4/T5の変異は13/7/13/12/18/21変更をそれぞれ実行失敗で検出。T6の最初の同値変異1件は捨てず記録し、正しい変異へ修正した。compile errorを検出数へ混ぜず、各復元後も試験を再実行した

正式testメトリクスpassed=131は主行列Linuxのpure hostserver105＋別package ebcdic26である。Windowsは同一caseを別OSで確認したものとして別記し、client149/Node無し/Source条件数を足し合わせない。

## 受け入れ基準ごとの判定

親requirementsの全ACを完了にする子ではない。親tasks T1のsliceについて判定する。

| 親AC | 子01の判定と証拠 | 親へ残す範囲 |
|---|---|---|
| AC1 | slice pass: 新native名前/値/引数/能力、strict/RLE/wire/診断の公開面とSource/観測の出所、互換/移行無し | async consumer、定義/CL、service、queue、PCML |
| AC3 | slice pass: precision63、NaN raw bits、byte幅、usage/null、要求/宣言/実長、raw keeper/typed失敗、unknown保持 | service戻りABIとPCML値/実業務呼出し |
| AC6 | slice pass: lower-only予算、事前検査/予約、秘密非露出/消去所有、pure/I/O分離、意味ある変異 | async期限/取消の全操作、XML/PCML予算と外部入力 |
| AC7 | slice内OS/compiled Node無し/基盤smokeを確認 | 全consumerの結合・安全実機・Windows GUI/配布は親統合test |
| AC2/AC4/AC5 | このsliceでは未完了 | 子02以降/親統合testで検証 |

Sourceによるrootの実機確認は属性warning/fatal/format discriminatorの事実確定であり、native business clientの実機成功ではない。ACSの情報廃棄に対するEuro表示/NaN等の限定例外とraw保持、短い属性拒否の未確認はdecisions D3/D5/D7/D13/D14へ辿る。

## 失敗の証跡

この正式testラウンドでは失敗が発生していない。coding中の初期regression/compiler/lint失敗は各taskのverificationとdecisionsに保持し、正式testのsent_backへ水増ししない。

## 起動確認（smoke）

Linuxで `cargo build --workspace --offline --locked` と `cargo build -p ts5250-scs --examples --offline --locked` が成功した現物を使用し、root所有の専用Xvfbでaidev smokeを実行した。以下は生出力。

```text
smoke: 20261116-native-hostserver-program/01-pure-program
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-hostserver-program に刻みます
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)
```

新規入口はpure Rust library APIだけでCLI/subcommandを追加していないためsmokeCommandsは増やさない。既存Rust HTTP/native Tauri起動とSCSの初期利用状態を回帰した。これをprogram送受信や実socket/GUI businessの合格に読み替えない。

## 未検証の穴（skip / 環境不足）

- ランナーのignoredは両OS全行0。未実装sliceをskip/passへ変えていない
- CommandClientの認証version移譲、通常相関/16MiB prefix検査/属性warning、deadline/guard/取消、fatal/未知RC後の状態は子02以降。Supported envelopeだけで再利用を決めない
- service ABI、定義/CL/cache、QMHRCVM、PCML、native実機 businessは子03〜05と親統合testへ残す
- GUI操作感/OS IME/Windows GUI businessやmac実機はこの子のunitの成功範囲外。mac実機無しを確認済みとして保持する
- 旧DS検証は現hostへSourceのadvertised DS/optionを変えて測ったもので、古いhost版そのものの検証ではない。全warning値/短い属性拒否/未知metadata意味も未確認
