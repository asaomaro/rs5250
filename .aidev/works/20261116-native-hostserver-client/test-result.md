# テスト結果: nativeホストサーバーclient

## 実行したもの

T7の修正後source（3399fcf）について、正式test開始時にもt7-verification.jsonの全source SHAを現物へ照合し一致を確認した。T7で直前に実行した全体行列を採用し、source変更が無い同じ全試験を重複実行しない。正式test段階ではrequired smokeを改めて実行した。実機と生I/Oの実行はrootが担当し、一次資料の照合を委譲していない。

| 実行コマンドの構成 | Linux passed/fail/ignore | Windows passed/fail/ignore |
|---|---:|---:|
| cargo test --workspace --all-targets --offline --locked（default） | 480/0/0 | 479/0/0 |
| 同上 --features ts5250-hostserver/client | 524/0/0 | 523/0/0 |
| client行列の同じcompiled 55成果物をNode無しPATHで再実行 | 524/0/0 | 523/0/0 |
| cargo test -p ts5250-hostserver --no-default-features --all-targets --offline --locked | 55/0/0 | 55/0/0 |
| hostserver client package単独（T8） | 99/0/0 | 99/0/0 |

fmt、両feature行列のworkspace build/clippy（-D warnings）、SCS/TN5250/hostserver examples事前buildは両OS成功。Node/npm/npx無しPATHと新targetでclient examplesのcold buildが両OS成功。これは全GUI workspace cold buildではない。各構成/replayは重なるためunique coverageへ足さない。approve testのpassed=1047はclient workspaceの2OS実行回数524+523だけとし、default/pure/replay/live/fixture行を加算しない。

詳細receipt: t7-linux-workspace.json、t7-windows-workspace.json、t7-linux-workspace-node-free.json、t7-node-free-cold-build.json、t8-verification.json。各taskの変異はt2/t3/t4/t5/t6/t8の個別receiptを参照し、重複する規則を累積unique件数として合算しない。

## 受け入れ基準ごとの判定

- AC1: pass — T1の旧Node keepalive/文字列hint撤去、pure mapperとSource数値、F11/F12の原典/反復、現行API/後続責務の公開手順を確認。旧設定/値/API互換・初回移行・stubを追加していない
- AC2: pass — 属性/単独signon/全6service seed/start/normal close、明示port/探索、TLS明示CA/name/IP/chain/time、追加factor能力/host拒否を通常試験で検証。許可済み平文実機はACS bundled JTOpen/native Linux/native Windowsの3経路を各2反復し、各回7操作全成功。TLS実機は未確認でloopbackの検証と区別
- AC3: pass — scoped DNS UDP/TCP、stage/overallの前後検査、partial send注入/read/timeout/future Drop、next_frameだけ取消、明示finish/poisoning、counter枯渇、raw0独立、peer EOF/資源終了を確認。書込試行後のPossiblySentを未送信に落とさず、自動再送無し。同期準備/CPU/OS schedulingの即時中断は保証範囲外
- AC4: pass — header before body、foreign server/correlation、exchange64frame/32MiB、CA/host/timeouts/DNS cap、固定errorと所有秘密・redacted、probe全入力事前検査/出力予約を確認。T8の最低7byte/全尾部借用は33合成条件とpublic全5levelで検証し6変異をruntime検出。OOM abort/依存・OSの全copy消去まで主張しない
- AC5: pass — bootstrap/probeの実consumerがpure auth/handshakeと単一transport/leaseを利用する。client feature offのnormal treeにTokio/rustls/Hickory/getrandom無し。DDM/HOSTCNN/token/業務操作を後続責務として具体化し、公開byte逃げ道や未使用business skeletonを作っていない
- AC6: pass — 上表の両OS/Node無し/cold build、下記の起動、実機3経路2反復、公開docsと親T3への手順を確認。親チェックは正式deliver時に行う。TLS/mac/GUI結線等の未確認を以下へ明示

## 失敗の証跡

正式testラウンドでは新しい失敗は発生していない。coding/T7で観測した初期失敗を消さずに引き継ぐ。下記はその実runの出力で、秘密入力・実reply本文を再構成していない。env-file名だけはローカル情報として一般表記にしている。

```text
$ node --env-file=<ignore済みローカルenv> /tmp/ts5250-host-client-t7-live.mjs
{"repetition":1,"route":"acs_bundled_jt400","ok":true}
{"repetition":1,"route":"native_linux","ok":false}
```

終了code1。t7-live-initial-failure.jsonでNative verify_signonがInvalidFrame/Authenticate/PossiblySent、全6general成功。2新規proxy接続のnumeric構造（t7-signon-structure.json）、Source直読/2JVM33合成条件でdate exact7仮定を撤回し、T8を独立点検/local commitしてから再検証した。修正後は全3経路2反復成功（t7-live-verification.json）。これはwire同一性やremote job終了ackではない。

Windows起動検証の最初の呼出しは、rootがREADMEのprocess限定ExecutionPolicy指定を落としており、script開始前に拒否された。以下はその生出力で、本体のruntime失敗とは数えない。

```text
& : ファイル \\wsl.localhost\Ubuntu\workspaces\ts5250-rust\scripts\windows-smoke-checks.ps1 を読み込めません。ファイル \\wsl.localhost\U
buntu\workspaces\ts5250-rust\scripts\windows-smoke-checks.ps1 はデジタル署名されていません。このスクリプトは現在のシステムでは実行できません。スクリプトの実行および実行ポリシー
の設定の詳細については、「about_Execution_Policies」(https://go.microsoft.com/fwlink/?LinkID=135170) を参照してください。
発生場所 行:6 文字:3
+ & .\scripts\windows-smoke-checks.ps1
+   ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
    + CategoryInfo          : セキュリティ エラー: (: ) []、ParentContainsErrorRecordException
    + FullyQualifiedErrorId : UnauthorizedAccess
```

次のwrapperはhelper成功後の未設定LASTEXITCODEを誤判定し、launcherを実行しなかった。これもlauncher成功へ数えない。最終は別processでmainを実行し、5scenarioの完全な結果を検査した（t7-windows-smoke.json）。OS policy変更無し。

T3の最初のWindows backpressure fixtureは32MiB writeが完了し、buffer設定後も同じ条件が成立しなかった。t3-windows-backpressure-initial-failure.jsonに9pass/1failと初期条件を保持。現在のpartial-write試験は実TCPへ8byteを出した後の明示test-only Pending注入であり、OSのnative backpressure観測へ言い換えない。古いcargo生出力をここで再構成していない。

## 起動確認（smoke）

正式test段階でrootが専用Xvfbを所有してaidev smokeを実行した。以下はその生出力。

```text
smoke: 20261116-native-hostserver-client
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

新しいprobe入口はoptional client featureのexampleで、既定smokeへclient buildを強制しないためsmokeCommandsへ追加しない。代わりに、明示featureのcompiled blackbox6試験で属性/認証/start/close/TLS/timeout/入力拒否/秘匿を起動から終了まで確認し、両OSのNode無し再実行と実機でも実consumerを通している。

Windowsはhelper型検査とlauncher5scenario成功。standalone停止はforcedでありCtrl+C graceful停止とは扱わない。Windows SCS trusted-inputのT7再実行ではない。LinuxのSCS4case85step/7fonts成功もOS clipboard/実印刷/IME/host UIの完成には広げない。

## 未検証の穴（skip / 環境不足）

自動runnerのfailed/ignoredはいずれも0だが、次は未確認である。

- 実機TLS（指定された検証条件は平文）。CA/name/IP/鎖/時刻・期限切れは両OSloopbackで確認、CRL/OCSPの失効照会はclientに設定していない
- macOS実機（ユーザーから実機無しと明示）
- dateの8byte目以降の意味。全payloadを保持し、意味/単位を推測していない
- Windows OS自体が生むpartial write/backpressureの実観測。注入/通常native TCP/TLSの試験を区別
- OS IME/clipboard/実印刷/PDF/長時間運転とhost UI統合。DDM専用bootstrap/HOSTCNN/token、SQL/IFS等の業務操作/HTTP/MCP/永続設定/新UIは別の後続scope
- caller/runtimeがpollを止める間の即時取消、固定CPU/同期準備の強制中断、OS/依存の全buffer消去とOOM abortからの回復
