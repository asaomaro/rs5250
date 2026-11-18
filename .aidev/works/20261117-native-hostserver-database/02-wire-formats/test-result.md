# 検証記録: SQL pure wire / metadata / rows

前半はcoding内のタスク別検証、末尾は正式test工程の記録です。子02のpure wire/所有・予算契約を検証し、親のnative会話・資源台帳・stream・実機統合の合格とは区別します。

## T8: marker binding

- 最終Linux/native Windows MSVC: SQL libraryと全database/numeric_allocationをdefault215/client254、各15bin、failed0/ignored0。doc44、client examples build・all-targets Clippy・fmt check成功
- 両OSのcompiled15bin/client254をnode/npm/npx無しPATHで再実行して成功。Java/実ホストを通常testへ要求していません
- 独立taskcheckはR1 should1（行幅の負境界がValueBytesと重複）、修正後R2 findings0。複数fieldのstride8/value4をRowBytes4/ValueBytes4で拒否し、count/encodeの原子性を確認
- verification/t8-mutations.json:24意味変異すべてruntime failure、source完全復元。NULL/default/unassigned/output、指標/方向/型、header/field/work/retention/current cap、request出力bitとLOC echoを別々に反証
- verification/t8-mutations-initial.json: header変異の型推論compile失敗を記録。最終runtime反証へ数えず、変異表現を修正して全24件を同じsnapshotから再実行
- 初回のfixture helper shadowingによるcompile失敗とClippy tuple指摘はD54のとおり点検前に修正。最終行列は修正・反証・復元後のものです
- 証拠: verification/t8-linux.json、t8-windows.json、t8-mutations.json。Sourceの別条件実測/初回未解決は親research F56–F59と親verificationの別receiptを参照

実際のRust SQL会話、CALL/output marker、LOCのremote能力/寿命、全workspace/GUIの合格を主張しません。正式test/reviewと03/04/06・親統合の範囲を残します。R2後の変更は原典class/methodの参照コメントだけで、実装/test semanticsは変更していません。


## T9: LOB pure request/reply

- 最終Linux/native Windows MSVC: SQL library＋全database/numeric_allocationのdefault230/client269、各16bin、failed0/ignored0。doc49、client examples build・all-targets Clippy・fmt check成功
- 両OSのcompiled16bin/client269をnode/npm/npx無しPATHで再実行して成功。Java/実ホストを通常testへ要求していません
- 独立点検R1 should1（返信DATAの初回ChunkBytes負境界不足）、修正後R2 findings0。Graphic宣言2/実4byteを上限3で拒否・4で受理し、失敗時ledger完全復元を確認
- RLE wrapperのlogical CP380f/3810を再展開せず解析し、保持expanded allocationの現在capも検査
- verification/t9-mutations.json:26意味変異すべてruntime failure/source完全復元。unit、prefix/byte長、column role/ordinal、bitmap/truncate、empty/unknown/negative、total-vs-chunk、初回/current cap、native headers/scratch、RLE、offset clampを個別に反証
- verification/t9-precheck-initial.json: 初回Clippy、root期待workの7slot漏れ、追加RLE fixtureの相互関係を満たさないpolicyを非合格として分離。製品を弱めずtest helper/期待式を訂正し、最終検証は修正・反証・復元後のもの
- 親research F60と親verification/source-lob-wire.json: Source network無し2fresh・各10packet/返信getterの別証拠。初回literalのFFFF接頭辞不足も別receiptへ保存

T9完了時も正式testは未開始です。crossと正式full package/workspace/smokeの結果を後から追記します。実通信、remote資源の権限/寿命、stream decoder、GUI等は03/04/06・親統合の範囲で、pure検証から合格を補完しません。


## cross: 共有backing容量とviewの補正

- cross R1 must1: retain_parameterの新しいviewが、旧policyで受理した大きい共有backingを現在capで再検査しなかった。共通checked_view_rangeへ実capacity/kindとscalar/record別のview capを集約し、公開sliceも同じ核を使う
- 新規回帰2件: Frame/ExpandedのCP50・論理frame96・実capacity256をcap64/128で拒否/actual capで受理。Frame/Expanded/Rowのspare capacity、空view、scalar ValueBytesとnon-scalar record capの独立、失敗時ledger不変を確認
- 6意味変異すべてruntime failure/source完全復元。cross R2 findings0
- 最終両OS SQL対象default232/client271/doc49、compiled Node無し271/16bin、examples/Clippy/fmt成功。証拠: verification/crossfix-linux.json、crossfix-windows.json、crossfix-mutations.json

この補正までの記録はcoding内の検証です。full workspaceと正式smoke/レビューの合格は、正式test工程の結果として別途追記します。


## 実行したもの（正式test）

検証対象commitは07bae5e。Linuxとnative Windows MSVCは直列、Cargoも同時に1つだけ実行しました。途中のtask単位snapshotを最終結果へ混ぜていません。

| 構成 | Linux | Windows | failed / ignored |
|---|---:|---:|---:|
| workspace default / all-targets | 971件 / 104bin | 970件 / 104bin | 0 / 0 |
| workspace client / all-targets | 1121件 / 106bin | 1120件 / 106bin | 0 / 0 |
| hostserver doc | 49 | 49 | 0 / 0 |
| compiled hostserver client・Node無しPATH | 683件 / 61bin | 683件 / 61bin | 0 / 0 |

両OSでworkspace build、SCS examples、hostserver client examples、workspace client/all-targets Clippyが成功。repositoryのfmt checkも成功しました。default/clientの引数はfeature有無を明示し、旧Node reference workspaceはCargo workspaceから除外したままです。

Windowsの1件差は既存server試験symlinks_and_special_files_are_rejected_in_permitted_treesの#[cfg(unix)]によります。名前をLF/CRLF正規化して差分比較し、差はこの1件だけでした。ignored扱いの成功へ変換していません。Unix socket/Unix symlinkの試験をWindowsで行ったとは主張しません。

証拠: verification/formal-linux.json・formal-windows.json・formal-platform-difference.json。メトリクスpassed5646は上表の実行case数の合計で、同じcaseの構成別/Node無し再実行を別検証として数えます。build/Clippy/fmtとsmoke5commandはこのcase数へ足していません。

## 受け入れ基準ごとの判定（子02の担当範囲）

| AC | slice判定 | 根拠 / 親・後続の担当 |
|---|---|---|
| AC1 | pass | 新規pure module/typed契約と明示Unsupported。旧Node互換/初回移行を追加していません |
| AC2 | pass | attributes/request/reply/diagnostic/RLE/format/row/bindingの合成境界と現在cap。認証済みSQL会話・statement/result運用は03/06 |
| AC3 | pass | 01の共有scalar/numeric/strict codecへ結線し、nullable/scale/byte-unit/精度/unknown/mappingを区別。native typed liveは06 |
| AC4 | pass | private LOC wire、単位/長さ/有界chunkとread/write/truncate/freeのpure契約。remote権限/寿命/stream decoderは03/04 |
| AC5 | pass | operation別transaction/cancel要求のwire検証と明示値。tx/epoch/lease/poison・実取消は05 |
| AC6 | pass | actual capacity/headers/保持lease/累積work/事前入場/redacted/zeroizing/pure-client分離。全taskの意味変異とcross補正を確認 |
| AC7（親） | このsliceの証拠を引渡し | 両OS/Node無し/smoke/Source factsを記録。Source/native実機対照・公開reference・親統合は06/親 |

親全ACを完了扱いにはせず、実装境界はtasks.mdのT1〜T9と親tasksの02に限定します。task点検/Crossは正式60reviewの代替ではありません。

## 失敗の証跡（正式test）

正式testの最終行列とsmokeはすべてexit0で、test→codingの差し戻しはありません。coding中の非合格はT8/T9/cross節とinitial receiptへ別に記録しています。Source初回不明状態は親research F59のままです。

## 起動確認（smoke）

新しいHTTP/CLI/GUIの入口は追加していません。既存smokeCommandsの5本で起動/終了を確認しました。専用Xvfb :199を所有して開始/終了し、共有WSLgやWindows desktopのfocusとは区別しています。aidevがsmoke結果を親metricsへ記録する仕様も出力のとおりです。

```text
smoke: 20261117-native-hostserver-database/02-wire-formats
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
Ran 21 tests in 1.565s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

証拠: verification/formal-smoke.json。WebKitのdeprecated API warningはstderrに出ましたが、exit0で全command完了です。SCSの85step/4caseはDOM/描画/Selection/print CSSなどの範囲で、OS clipboard・実印刷/PDF・IMEを検証した意味ではありません。

## 未検証の穴（skip / 環境不足）

- この子02はpure sliceで、native SQL接続/statement-result台帳、remote LOCの権限/世代/寿命、strict stream decoder、tx/cancel、実機対照probe/UI結線は03〜06/親で行います。typed diagnosticsとrows/LOBの同時利用を、body再コピー/RLE再展開無しで結線するshared-envelope seamも03で確認します
- Program親のWindows trusted focus/native入力GUIはScreen-saver desktopのため未完了のまま。今回のWindows headless/native compiled検証やLinux Xvfb成功で埋めていません。通常desktop復帰後は同親の保留検証を再開します
- mac実機無し、実ホストTLS、実IME、OS clipboard、実印刷/PDF、長時間運用は未確認。WindowsでUnix限定のsymlink/special-file試験を実施したという記録にもしていません
- 親F59の初回Source DGTT probeはstage4失敗・詳細未分類・remote_unknown=true。別条件の2fresh成功/同会話DROP ackを初回状態の解消へ読み替えず、別会話cleanupはしていません
- 各Source pure/live receiptは記録した版/条件の証拠のみで、すべてのhost発行形式/SQL/CALL/CCSID/方向やnative会話成功を一般化しません
