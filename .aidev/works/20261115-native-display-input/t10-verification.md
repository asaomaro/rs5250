# T10検証（最終Windows native回帰完了）

T9 commit3d7373e/clean後に着手。T10実装はprobe/契約試験2fileの11追加試験、reference4docs。code追加探索0、docsは指定範囲とpublic型/schemaだけ。旧Node/TS互換・初回移行なし。

Linux42 binaries/423pass/0fail/0ignored/warnings0、Windows42 binaries/422pass/0fail/0ignored。既存Unix固有1件差。両OS fmt/workspace build/SCS examples/TN examples/clippy -D warnings/testすべてexit0。compiled両42本をNode無しPATHで再実行成功、同試験の反復は加算しない。初期と最終Linux sourceは同bytes、9変異後は通常examplesを再buildして全test成功

Source96AID targetの全logical返信digest/後続READ/statusがcompiled両OSで一致。Source2入口の重複は独立native pathへ加算しない。新referenceの独立合成JSONも両OSで3step applied/X受理/Enter返信1を確認。

実機: F110/t10-live-comparison.json。2独立接続のactualACS/replay/Linux/Windows比較一致。payload/text/返信/deriveddigestはRAMのみ、gate後上り転送0。Linuxnative launcher5＋SCS4cases85steps成功（t10-linux-smoke.md）。WindowsGUIは過去2分quiet失効後の新タイミングをasync質問済み、まだ実行しない。

T10 R1指摘0。9 targeted mutationすべてruntime検出、compile failure0、元byte/hash復帰。replydomain/順序重複、単scalar、Sysreq全宣言union/解除時破棄/再Sysreq、Ignored結果、fatalclose、1024宣言上限。詳細t10-mutation-results.json。cross/正式coding-test-review-deliverは別工程、未実施。

logs: /tmp/ts5250-input-t10-{first-test,initial-windows-summary,linux-compiled,compiled-replay-linux,compiled-replay-windows,mutations,final-linux-summary}.log。安全metadataのみのreceiptをworkへ保持する。

## cross R1修正（D51）

T9のglobal inactive ownershipと既存WCC reset/eraseのpaired漏れ1件をrootがpublic回帰で再現（active1920/index3432 panic）。checked physical核へ統一後、modified有無×全8WCCgroupの16native組合せが成功。Source別2JVM×2入口の14行はF111の未modified欄であり、D48のG→X情報損失は通常parityと分離する。新native1試験でLinux合計424。各reset/erase read/write/MDTを退行させる4変異をすべてruntime検出/compile0/元bytes復帰。T10当初9変異と別計数、計13。

Source測定が作ったHODData/version.txt（21byteのASCII版情報）を内容の転記なしでscratchへ移した。vendor生成物を追跡へ入れず、以後のJava子processはscratchをcwdにする。payload/text/返信/digestの記録ではない。

Windows/両OScompiled/liveはD51修正後の最終sourceで再確認中。先行423/422と最終424/423を混同しない。

D51最終結果: Linux42binary424pass/Windows42binary423pass/両fail0。両OS6checksすべて0、compiled各42本Node無し成功、96SourceAID目標各OS一致、liveも修正後sourceで追加2接続再比較一致。前の423/422は履歴として保持。source/codeの変更が無い既存launcher/SCSのLinuxGUI証跡はhashで再利用する。WindowsGUIは新quietの回答待ちで未実施

## 最終独立点検と現在の待ち

T10 R2/Cross R2ともCHECK ok/FINDINGS0。Windows helper2suitesはexit0。cross R1のmust1はD51で解消済み。source/docs/fixtureはt10-source-sha256.jsonと一致、Linux GUI基盤/SCSのt10-linux-smoke-sha256.jsonも一致。

未実施は共有WindowsGUIのnative launcher/SCS実操作と、それを要するT10完了後の正式coding/test/review/deliver。先の2分quietは失効し、asyncで新quietタイミングを問い合わせ済み・未回答。scripts/scs-html-native.ps1のnative_input_intervened/native_click_obstructedとforeground/owned-window検査を弱めず、本人の操作と競合しないタイミングを待つ。承認待ちをpass/skipへ変えず、T10未チェック・未コミットを保持する。既存compiled WindowsバイナリとGUI-only wrapperの実行準備は済み。

## Windows実操作の今回の結果と退避

ユーザー許可後の2runはnative起動5case成功、SCS実操作前のfocusで環境不成立。これらを帳票passへ数えない。

```
$ python3 /tmp/ts5250-input-t10-windows-gui-only.py
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
{"stage":"main-focus","reason":"native_cursor_read_failed","event":"scs-native-failed"}
$ python3 /tmp/ts5250-input-t10-wake-desktop.py
{"wakeMouseEvents":0,"errorCode":5,"inputDesktop":"Screen-saver"}
```

Default threadからScreen-saver input desktopへの通常のwakeもアクセス拒否。ユーザーの「難しければ他の作業」指示によりD52でcheckpoint commit後に独立hostserverへ切替。T10/AC6/正式工程は未完、要件もguardも変更しない。

## ロック解除後の最終確認（D53、現行判定）

ユーザーの解除連絡後はDefault input desktopとカーソル取得可能を確認。最初の元scriptはmain-focus/native_click_obstructed、次はreading-width-verify-16/document_focus、SCS単独はmain-focus/native_cursor_position_changedで停止した。診断出力を足したscratch scriptの4case成功は正式結果に数えない。元script/ガードに変更無し。

ユーザーの「今から操作しません」直後の元GUI-only wrapperはexit0。Windows native launcher5case、SCS WebView2全4case（28/22/13/22=85step、各7font candidate）がtrustedInput/documentFocus/noNodePathすべてtrueで成功。安全な生出力t10-windows-native-output.txt、条件とhashはt10-windows-native-verification.json。先の環境失敗を削除せず、最終成功と区別する。

checkpoint1713dc8以後、TN5250/SCS/screen/desktop/webとGUI script群の製品差分0。t10-source-sha256の製品/公開reference全9件とLinux smoke対象33件のhash一致。親tasks.mdだけは独立hostserver作業の進捗更新によりhashが変わった（製品差分ではない）。既存424/423・42binaryの最終T10検証は維持し、H0 workの同一TN実装を含む新しいworkspace全検証474/473・49binaryも補助根拠として再利用する。H0追加50を入力機能の新規試験へ加算しない。実機2接続RAM比較と96AID各OS replayは製品不変により再利用、機密を再取得/保存しない。

T10 R2/cross R2は既に上限2回/未解消0、コード変更が無いため第3回を起動しない。正式60 reviewはこれから別contextとrootの全体観点で行う。T10/必要AC6を完了とし、task完了commit後に正式coding/test/review/deliverを進める。
