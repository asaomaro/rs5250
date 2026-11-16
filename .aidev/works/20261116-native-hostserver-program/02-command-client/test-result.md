# テスト結果: command clientとservice consumer

## 対象と採用した検証

本子は親tasks T2のconsumer sliceで、T1..T5は各検証/独立点検/strict/local commitを終えた。code HEADはa570afa。T5の最終行列からソースが変わっていないことを確認し、同じ入力の検証を採用する（verification/formal-source-snapshot.json）。正式test工程で185件をもう一度実行したという記録ではない。新規にworkspace/examples buildと起動確認を実行した。

| 検証 | Linux | Windows native MSVC |
|---|---:|---:|
| hostserver pure all-targets | 113 pass / 0 fail / 0 ignored（19binary） | 同左 |
| hostserver client all-targets | 185 pass / 0 fail / 0 ignored（20binary） | 同左 |
| 同client compiled成果物をNode無しPATHから再実行 | 185 pass / 0 fail / 0 ignored（20成果物） | 同左 |
| 文書の実Rust断片を外部Cargo利用側でoffline/locked check | exit0（実行なし） | exit0（実行なし） |

pureはclientに内包され、OS間/Node無しの再実行も重なるので合算しない。test承認のpassedはLinux client185の関数単位件数だけを採る。0 ignoredは実行した行列の値で、下記の親統合/実機/GUIまで全確認した意味ではない。証拠はverification/t5-{linux,windows,doc-linux,doc-windows,restored}.json。

- Cargo client/pure examplesの事前build、両構成clippy -D warnings、Linux fmt/pure/workspace checkは各exit0
- coding内の個別変異はT1 10/T2 12/T3 15/T4 8/T5 7の計52実行が全て行動失敗で検出され、原文復元した。同一規則を異なる経路で壊す例を含み、52個の独立した不変条件や185とは別のunique testとは数えない
- 最後の復元後はLinux client内部31/公開peer15が0失敗、原文一致を確認。T5のruntime修正は無く、2cfg(test) helperと回帰/手順だけ
- 正式test追加コマンド: cargo build --workspace --offline --locked、cargo build -p ts5250-scs --examples --offline --locked — 各exit0

## 受け入れ基準ごとの判定（本子の範囲）

- AC1: pass — 新規native CommandClient/CommandOptions/OperationError/OpenError/raw result/disposition、service planの境界が明確。ACS直読のRC表とpure ABI数値観測に紐づく。旧Node API/設定/移行層は追加していない
- AC2: pass（本子consumer）— 同一認証済みsocketの属性→command/program/service→raw0 close、正常host拒否後再利用、fatal/未知/Unsupportedのraw付きClosed、API拒否とerrnoをpeerで確認。定義/message queue/安全実機は親に残す
- AC3: pass（本子consumer）— effective frame capをproducerと受信prefixで共有し、request/replyのBudgetを分離。service 7prefix/Output専用/型の幅/元引数index/typedErr時raw保持をpureとpeerで確認。基礎のstrict/値/RLEはreview済み子01を消費する
- AC4: 対象外 — PCMLは子04の担当であり、この子で完了扱いにしない
- AC5: pass（単独mock）— preflightの入力拒否でsocket/counter不変、単一絶対期限、取消/partial header/body/EOF/stale correlation/counter枯渇/guard最終復帰を確認。8TCP bytes＋Pendingは既存明示故障注入。OS由来backpressureの実観測ではない
- AC6: pass（本子）— allocation前予算、pure/I/Oの分離、固定error/秘匿format/所有した文字の消去と保証限界、意味あるmutationを確認。PCMLの入力予算は子04に残す。認可を迂回する上位adapterを追加していない
- AC7: 本子のtask割当外 — 両OS package/Node無し/文書例の型検査とLinux起動を本子成果として記録した。全workspace行列・Windows launcher・安全実機・親T4/後続の最終handoffは子05と親統合で完了させる

親の全ACを達成したという判定ではなく、親requirementsのcheckboxも変更しない。

## 失敗の証跡

この正式testラウンドでは失敗は発生していない。coding中の初回失敗はD6/D11/D14とverification/t{2,3,5}-initial*へ残した。T3は誤ったparse失敗deliveryの期待値を直し、T5のWindows10054はpeer到達仮定を破棄してqueued/確認済みlateの二経路へ修正した。手動rustcのE0463は成功扱いにせず、両OSの外部Cargo利用側で文書例を検査し直した。

## 起動確認（smoke）

専用Xvfb :199を一時所有し、X11/software renderingで実行、終了後そのXvfbだけを停止した。既存smokeCommandsのHTTP/Tauri5scenarioとSCS4case85step/7font候補が成功。新しいCLI/probe操作やGUI入口を追加していないためsmokeCommandsは増やさない。新library APIは上のpeer/外部Cargoの検証で扱い、smokeを実機業務成功へ読み替えない。生出力:

```
smoke: 20261116-native-hostserver-program/02-command-client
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

## 未検証の穴（skip / 環境不足）

- 本子の通常行列にignored/skippedは0。native businessの標準getter/own-job/定義/QTEMPの安全実機とSource対比は全consumerが揃う親統合で実施する。SourceのRC表は実ACS制御フローであり全fatal wireの実観測ではない
- 子03の定義XML/CL/message queueと子04のPCML、子05の新しいbounded probeは未実装で本子の合格に含めない。後続は同じguard/期限/消去ownerを使う
- Windows GUI、実機TLS、macOS実機、Windows OS-origin write stall、OS IME/clipboard/実印刷/PDF/長時間運転はここで検証していない。Linux smokeはこれらを代替しない
- extra旧返信を次のreadで見つける場合、次要求が送信され得る。TCP resetでpeer到達が失われる場合もある。PossiblySentからremote rollback/未実行/終了ackを推測せず自動再送しない
- caller/OS/暗号依存/allocator内部の全コピーの消去や、同期CPU処理の即時preemptionは保証しない。H1の明示CA/TLSポリシー/失効照会未実装を変更していない
