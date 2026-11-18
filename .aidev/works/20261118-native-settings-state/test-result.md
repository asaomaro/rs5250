# テスト結果 — 新規利用者向けの設定・秘密・状態保存

## T1. 認可と検証済み入力

server全ターゲットはLinuxで17件、WindowsネイティブMSVCで16件が通過しました。差の1件は既存のUnix限定symlink試験です。両OSで新規4件が通過し、認証モード×3アクター×4scopeの許可と拒否、IDと表示名のバイト境界、接続先とポートの拒否、装置パターン保持を確認しました。Clippyとfmtも通過しました。

認証モードを無視した場合とID上限を超えて受理した場合の変異2件で試験が失敗しました。元のソースを復元し、独立点検の指摘は0件です。証跡は `verification/t1-linux.json`、`verification/t1-windows.json`、`verification/t1-mutations.json` です。

## T2. 設定のロックとスナップショット置換

Linuxのserver全ターゲット21件、Windowsネイティブ20件が通過しました。設定関連は各8件です。別プロセスによる排他を事前調査で両OS各2回確認し、実装では競合して開く操作の拒否と解除後の読み込みを通常試験に含めました。破損・未知バージョン・重複キー・未対応フィールド・容量超過を読み込み時に拒否しました。Clippyとfmtが通過しました。

部分書き込み・置換前・置換後の同期失敗を試験に注入し、返却分類、メモリーとディスク、再起動後の値を検証しました。置換直前にメモリーを更新する変更と、置換後の同期失敗を未確定とする変更を検出し、元のソースを復元しました。証跡は `verification/t2-linux.json`、`verification/t2-windows.json`、`verification/t2-mutations.json` です。

## T3. 共有資格情報とプリンター方針

Linuxのserver全ターゲット23件、Windowsネイティブ22件が通過しました。設定関連は各10件です。合成秘密の暗号化と再読込、鍵なしのメタデータ投影、誤った鍵の起動拒否、別システムへ移した暗号文の拒否、環境変数の明示解決、共有権限と親の参照を確認しました。Clippy、fmt、独立点検を確認しました。

システムの暗号化コンテキストと文書の鍵照合を省く2変異は、回帰で検出して完全に復元しました。証跡は `verification/t3-linux.json`、`verification/t3-windows.json`、`verification/t3-mutations.json` です。

## T4. 個人の表示設定と記録マクロ

Linuxのserver全ターゲット25件、Windowsネイティブ24件が通過しました。設定関連は各12件です。所有者の隔離と既定表示設定、文字サイズの境界、秘匿したマクロの明示解決、公開値がIDとラベルだけとなること、再起動後の値と削除を確認しました。鍵がない場合も、既存の暗号文を保ったまま別の非秘密設定を変更できました。Clippy、fmt、独立点検を確認しました。

暗号文から所有者を束縛する部分と個人状態の鍵照合を外す変異を検出し、元のソースを復元しました。証跡は `verification/t4-linux.json`、`verification/t4-windows.json`、`verification/t4-mutations.json` です。

## T5. 共通起動への設定保存の結線

Linuxのserver・desktop全ターゲット29件、Windowsネイティブ28件が通過しました。実行ファイルは不正な鍵を固定診断で拒否し、秘密を診断に出さず、書き込み用のルートも作りません。正常起動中のロックと終了時の解放、静的資産配下の保存先の拒否、共通引数を確認しました。Clippy、fmt、独立点検を確認しました。

静的資産配下を許す変更と終了時にロックを解放しない変更を試験で検出し、完全に復元しました。証跡は `verification/t5-linux.json`、`verification/t5-windows.json`、`verification/t5-mutations.json` です。

## T6. 公開手順と実行ファイルの起動

Linuxは専用Xvfbでaidev smokeの8コマンドが通過し、Windowsネイティブの起動確認は5ケースが通過しました。両OSともNode.jsをPATHから外し、単独サーバーとTauriの成功3ケースは別々の合成保存先を実際に使用しました。Windowsでは親に設定した試験用の無効な鍵を引き継がないことも確認しました。Windows単独サーバーの停止はこの手順では強制、Tauriは正常です。

公開手順と対象範囲をREADMEと参照文書に反映し、独立点検は指摘0件でした。証跡は `verification/t6-linux.json` と `verification/t6-windows.json` です。

## 正式ラウンド1の失敗の証跡

Windowsネイティブのworkspace Clippyで、Unixの権限設定に使う変更可能な変数がWindowsでは不要と判定されました。Windowsのテスト自体はdefaultとclientとも成功しています。Clippyの終了コード101を受けてcodingに戻します。

```text
error: variable does not need to be mutable
  --> crates\server\src\settings\disk.rs:47:13
   |
47 |         let mut builder = fs::DirBuilder::new();
   |             ----^^^^^^^
   |
   |             help: remove this `mut`
   |
   = note: `-D unused-mut` implied by `-D warnings`
   = help: to override `-D warnings` add `#[allow(unused_mut)]`
```

## T7. Windowsの静的検査修正

Linuxのserver全ターゲット28件と対象Clippy、Windowsネイティブのworkspace client Clippyが成功しました。Unixの権限指定とWindowsの既存ACLを継承する作成方法を各分岐で維持しました。

## 正式ラウンド2（b3463d4）

WindowsのMSVC全段（default/client、Clippy、doc、Nodeなし全4バイナリー）が終了0。Linuxのbuild・両example build・default 1,003件は成功した。Linux clientでは `configured_state_lock_lives_until_server_shutdown` が停止直後の `SettingsStore::open` に失敗し、テストが終了101となった。原因の切り分けと再発防止をcodingへ差し戻す。

```text
thread 'configured_state_lock_lives_until_server_shutdown' (1676934) panicked at crates/server/tests/server.rs:479:5:
assertion failed: SettingsStore::open(&state_root, Authentication::Local, None).is_ok()
test result: FAILED. 14 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.04s
```

T8では、同じロックの記述子を複製した合成回帰で修正前 `StorageBusy`（終了101）、修正後に合格。次の所有者が取得してから旧複製を閉じても排他が残るところまで検査した。

## 正式テスト

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspace default／all-targets | 1004 | 1002 |
| workspace client／all-targets | 1336 | 1334 |
| Node.js無しでserverとdesktopのコンパイル済み試験を再実行 | 30 | 28 |
| hostserver default doctest | 49 | 49 |

正式承認の合格数4734は両OSのworkspace両構成とNode.js無しの再実行の合計です。構成をまたいで同じ試験を数えています。失敗とignoredは各0件です。Windowsとの差2件はLinux限定のsymlink試験と複製記述子の試験です。Rust固定依存の全workspace起動ビルドと必要examples、Clippy、fmtが通過しました。Windowsの実行ファイルによる保存先確認は `verification/formal-windows-launcher.json` です。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。空の新規保存先で書き込み、再起動。破損、未知形式、容量超過はファイルを保持して拒否 |
| AC2 | pass。ローカル、admin、一般利用者の判定と、共有・個人参照、信頼項目の境界 |
| AC3 | pass。資格情報・マクロのAES-GCM、鍵の不一致、暗号文と別ID・owner、公開と明示解決 |
| AC4 | pass。OS排他、部分書き込み、置換失敗、置換後同期失敗、終了と再オープン、両OSの保存 |
| AC5 | pass。Rustの起動とNode.jsを除いた試験、両OSの保存先を使うsmoke、後続のT13への手順 |

## 失敗の証跡

この正式ラウンドは失敗0件です。

## 起動確認

```text
smoke: 20261118-native-settings-state
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true, "settings_opened": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true, "settings_opened": false}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true, "settings_opened": false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 6, "cancel_cases": 2, "passed": 12, "nodefree_child": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 8 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.778s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.089s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## 未検証の範囲

Windowsで単独サーバーを停止するsmokeは強制終了です。通常終了はTauriの実起動と、両OSでの単独サーバーの所有者テストで確認しました。デバイス電源断時の耐性、macOS、OS ACLの外部変更、T13の認証・HTTP/MCP・端末画面への接続は対象外または未確認です。
