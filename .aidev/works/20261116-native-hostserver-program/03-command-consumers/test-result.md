# テスト結果: command定義・型付きCL・非program message queue

以下のR1記録は差し戻し前の履歴である。review R1の保持容量should1をT9で修正し、末尾の正式test R2が現在の判定となる。R1の成功を修正後sourceの成功へ転用していない。

## 実行したものと採用範囲

本子は親tasks T3のconsumer slice。T1..T8の実装/通常試験/独立点検/strict/local commitとcoding承認を終え、code HEADはd0b8d3b。T8後に製品・試験・文書が変わっていないことをverification/formal-source-snapshot.jsonの95 tracked package filesと個別hashで確認し、最終T8の両OS行列を採用した。正式test工程で274件をもう一度実行したという記録ではない。新規にworkspace/SCS examples buildと専用X11 smokeを実行した。

| 検証 | Linux | Windows native MSVC |
|---|---:|---:|
| hostserver pure all-targets | 178 pass / 0 fail / 0 ignored（29 binary） | 同左 |
| hostserver client all-targets | 274 pass / 0 fail / 0 ignored（30 binary） | 同左 |
| 同client compiledをNode無しPATHで再実行 | 274 pass / 0 fail / 0 ignored（30成果物） | 同左 |
| 実Rust文書例2本を外部Cargo利用側でcheck | offline / offline lockedの両方exit0、実行なし | 同左 |

pureはclientに内包され、OS間/Node無しの再実行も重なるため合算しない。test承認passedはLinux clientの274関数だけを採る。0 ignoredは行列の値で、下記の親統合/実機/GUIをすべて確認した意味ではない。証跡はverification/contracts-t8.json、t8-boundaries.mdとT1..T7の個別receipt。

- 両OS両featureの必要examples/clippy -D warnings、Linuxfmt/pure check/workspace client checkはexit0
- codingの反証は各task receiptへ個別保存。T3/T6で弱いfixtureの交絡を除いて再反証した履歴、T5の元CL値寿命、T8のcached元target寿命を保持。compile失敗を行動失敗の検出へ数えない。T8は旧製品exact1test red→最小drop修正greenを1件の反証として採り、同じ差分を再実行して件数を増やさない
- 正式testで新実行: `cargo build --workspace --offline --locked`、`cargo build -p ts5250-scs --examples --offline --locked` — 各exit0

## 受け入れ基準ごとの判定（本子の範囲）

- AC1: pass — bounded XML/CDML/typed CL/二段取得/queueのnative公開面・未対応条件を実物APIとreferenceへ対応付け、ACSの事実/複数観測へ辿れる。旧Node公開API/設定/JS値/移行入口は追加しない
- AC2: pass（本子pure/peer）— 同一認証済みsocket/counterで定義size/full→CL、snapshot利用、queue全actionと正常拒否/empty/API error/partial/typed failureを検証。Source実機観測はnative実機実行の代替にせず、安全native両OSは子05/親統合へ残す
- AC3: pass（本子）— QCDRCMDDの6引数/固定format/job CCSID/returnedとavailable、QMHRCVMの9/10引数/error input4zero/output8/非整列固定176/part範囲、virtual zeroのreturned-only image、XML/CLの型/文字/長さ/能力/予算を独立literalと境界回帰へ対応付けた。未返却availableをXMLや本文へ捏造せずrawとtyped失敗を分ける
- AC4: 対象外 — PCMLは子04の割当。本子XML readerの成功をPCML grammar/参照/配列/実行成功へ広げない
- AC5: pass（単独mock）— 一つの絶対期限/guard、複合操作間取消、最後の要求delivery、cache送信直前invalidate、preflight/cache hitの未送信、Foreverでもlocal期限維持/全action再送無し、late CPU閉鎖を反証。remote取消/rollback/業務成功を推測しない
- AC6: pass（本子）— 先行checked admission、累積Budget、secret owner/固定error/明示borrow、元CL値とcached元targetの応答待機前消去、pure/I/O境界を型/通常試験/反証で確認。quick-xml/Arc/allocator/caller/OSの全copy消去やOOM回復までは保証しない
- AC7: 本子task割当外 — 両OS package/Node無し/外部文書例とLinux起動を本子の証跡とする。新probe・全workspace行列・Windows launcher・安全native実機・親T4/後続の最終handoffは子05/親統合へ残す

親requirementsのcheckboxは変更せず、親全AC達成とは判定しない。

## 失敗の証跡

この正式testで採用した最終package行列に失敗はない。coding初期失敗は各receipt/D記録へ保存し、T8のold→new行動失敗もt8-target-lifetime.mdへ残した。起動確認前のscratch helperは2回失敗した。製品sourceの変更やtest→coding差し戻しではなく、表示環境準備を訂正して実際のaidev smokeを通した。次は実際の生出力を含む準備記録であり、失敗をskip/passへ変えたものではない。


製品sourceの失敗ではなく、scratch helperでaidev smokeを起動する前の失敗2件。失敗をskip/passへ変えず、既存の専用Xvfb起動手順へ戻して実際のsmokeを実行した。workspace/SCS examples buildは成功済み、これらhelper失敗で製品コードを変更していない。

```text
$ python3 /tmp/ts5250-host-program-03-formal-smoke.py
Traceback (most recent call last):
  File "/tmp/ts5250-host-program-03-formal-smoke.py", line 5, in <module>
    server=subprocess.Popen(['Xvfb','-displayfd','1','-screen','0','1440x1000x24','-nolisten','tcp'],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/subprocess.py", line 1026, in __init__
    self._execute_child(args, executable, preexec_fn, close_fds,
  File "/usr/lib/python3.12/subprocess.py", line 1955, in _execute_child
    raise child_exception_type(errno_num, err_msg, err_filename)
FileNotFoundError: [Errno 2] No such file or directory: 'Xvfb'
```

展開済み実行ファイルの明示pathへ直した後も、displayfd自動採番はreadyを通知できなかった。

```text
$ python3 /tmp/ts5250-host-program-03-formal-smoke.py
Traceback (most recent call last):
  File "/tmp/ts5250-host-program-03-formal-smoke.py", line 7, in <module>
    ready,_,_=select.select([server.stdout],[],[],10);assert ready,'no owned display announcement'
                                                             ^^^^^
AssertionError: no owned display announcement
```

read-onlyな診断で実際に得たstderr末尾（繰返し部分は省略）:

```text
_XSERVTransmkdir: Mode of /tmp/.X11-unix should be set to 1777
_XSERVTransSocketCreateListener: failed to bind listener
_XSERVTransSocketUNIXCreateListener: ...SocketCreateListener() failed
_XSERVTransMakeAllCOTSServerListeners: failed to create listener for unix
(EE) 
Fatal server error:
(EE) Failed to find a socket to listen on(EE) 
```

最終helperは前子の確認済み起動手順を再使用し、展開済みXvfbの明示path、専用display199、abstract Unix socket接続によるreadinessを使う。TCPはnolistenのまま、共有/tmp/.X11-unixの権限変更や他のdisplay/server操作はしない。終了時は自分が起動したPIDだけを停止する。通常のaidev smoke結果はtest-result.mdへそのまま保存する。

## 起動確認（smoke）

専用Xvfb :199のabstract Unix socketでreadyを確認し、X11/software renderingで実行した。自分のPIDだけを終了した。新しいCLI/probe操作やGUI入口は追加していないためsmokeCommandsは増やさず、新library APIはpeer/外部Cargo型検査を使う。このsmokeをhost業務・OS IME/clipboard/印刷・PCMLへ読み替えない。

```text
smoke: 20261116-native-hostserver-program/03-command-consumers
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-hostserver-program に刻みます
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## 未検証の穴（skip / 環境不足）

- 通常行列のignored/skippedは0。安全native businessの定義取得/typed CL/標準getter/own-job/queue/PCMLとSource対比は、全consumerと新probeが揃う子05/親統合で実施する。Sourceの定義/CL/own QTEMP queue観測だけでnative socket実行を合格へしない
- 子04 PCMLのcompile/参照/layout/typed結果、子05のbounded業務probe、親の全workspace/Windows起動と安全live、上位SQL/QGY/workflow/spool/HTTP/MCP/設定/UI結線は未完了。後続は同じprogram plan/guard/期限/予算を使う
- Windows GUI、実機TLS、macOS実機、OS由来partial-write stall、OS IME/clipboard/実印刷/PDF/長時間運転は本子で確認していない。Linux専用X11 smokeはこれらを代替しない
- 定義取得がCHOICEPGMを呼び得ること、二段取得がatomic snapshotでないことを維持する。第三要求/再送/cleanupコマンドを自動で増やさない
- unknown metadataは保存と構築対応を分ける。DATE/PNAME/未知validation、Current CL構築、未確認のhost版/業務固有成功は対応済みにしない
- 同期CPU処理の即時preemption、caller/OS/register/依存内部の全copy消去、標準allocator/ArcのOOM回復、remote close ack/取消完了は保証しない

## 正式test R2: T9修正後の判定

code HEADはb822808。95 tracked package filesと個別hashがT9の最終行列と一致することをverification/formal-r2-source-snapshot.jsonで確認し、capacity-t9.jsonの結果を採用した。R1のsnapshot/結果を上書きしない。正式test R2で275件をもう一度実行したという記録ではない。

| 検証 | Linux | Windows native MSVC |
|---|---:|---:|
| pure all-targets | 179 pass / 0 fail / 0 ignored | 同左 |
| client all-targets | 275 pass / 0 fail / 0 ignored | 同左 |
| 同30 compiledをNode無しPATHで再実行 | 275 pass / 0 fail / 0 ignored | 同左 |
| 実Rust文書例2本の外部Cargo check | offline / lockedともexit0、実行なし | 同左 |

各OS/feature/Node無しは重なるため合算しない。R2承認passedはLinux clientの275関数だけを採る。両feature examples/clippy、Linuxfmt/pure/workspace checkは各exit0。正式test R2で新実行したworkspace buildとSCS examples buildも各exit0。

AC1/2/3/5/6の本子範囲はR1と同じくpass。追加の保持量不整合は元Vec capacityを一つのsecret ownerから参照して修正し、digitsの意味/scale/precision/public APIを変えていない。64byte/1MiB予約・len1の独立回帰はcapacity直前拒否/exact成功を検査する。旧sourceでの行動失敗と修正後成功の生出力はt9-capacity-counterexample.md。AC4 PCMLとAC7親統合は未完了のまま、親AC checkboxを変更しない。

### R2の失敗の証跡

このラウンドでは失敗が発生していない。R1の環境準備失敗、正式reviewのshould1、T9での意図した旧製品の行動失敗は上の履歴と個別receiptへ保持した。

### R2の起動確認（smoke）

既存手順の専用Xvfb199/abstract Unix socketでreadyを確認し、X11/software renderingで実行、自分のPIDだけを停止した。新たなCLI/GUI入口は追加していないためsmokeCommandsは据え置き、新library APIはpeer/外部Cargo型検査で扱う。

```text
smoke: 20261116-native-hostserver-program/03-command-consumers
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-hostserver-program に刻みます
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

### R2の未検証の穴（skip / 環境不足）

通常行列のignoredは0。R1に列記した親の安全native実機/全workspace/Windows GUI、子04 PCML/子05 probe、上位adapter、実機TLS/macOS/OS IME/clipboard/実印刷/PDF/長時間運転、同期CPU即時preemption/caller・OS等の全copy消去/remote取消ackは未確認のまま。今回の保持量修正でそれらを成功へ昇格させない。
