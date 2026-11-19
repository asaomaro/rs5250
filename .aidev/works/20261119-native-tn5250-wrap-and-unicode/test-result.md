# 検証結果 — TN5250の語送りと複合Unicode継続欄

## T1

両OSのTN5250 client・printer全ターゲットで各596件が通過し、失敗とignoredは0件。LinuxのClippyも通過した。新規の定義試験は着手前にFCW 0x8680がUnsupportedFeatureとなり失敗した。実装後は一行と複数行、単独と継続の競合FFW、FCWの順、子フラグの継承、同位置SFを確認した。全体・部分復帰と不正な欄フラグの拒否も通過した。既存の破損試験が使っていたbit 2はWrapに割り当てたため、未割当のbit 3に更新し、両OSで再実行した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各599件。失敗とignoredは0件。LinuxのClippyも通過した。新規の公開入力試験は導入前の生バイトに語送りのNULが無く失敗した。導入後は両寸法の打鍵・挿入・Delete・Backspace・Erase EOF、長語と連続する空白、DBCS Openの行末、候補があふれたときに受理済み入力と隣の欄を保つことを確認した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各602件。失敗とignoredは0件。LinuxのClippyも通過した。導入前は継続欄の打鍵とD9/54の本文に語送りのNULが無く失敗した。導入後は両寸法で通常・逆SBAの登録順、独立欄、Open DBCSのSO/SI・ペア、単独と子SBAへのD9/54、カーソルとMDT、次のWTDを確認した。

## T4

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各608件が通過し、失敗とignoredは0件。LinuxのClippyも通過した。導入前の試験は複合UnicodeのSFで失敗した。追加6件は区間SBAと宣言幅、長い返送指定、完全な字、EBCDICの可逆なフォールバック、明示長TD、rawとcookedのNUL差、固定幅返送の拒否、補助平面・明示NULの保存と復帰、WCC消去を確認した。R1の未閉鎖SOは修正前に拒否されず、実送信バイトの状態を使う修正後にReplyCapacityとなった。従来のUnsupportedFeature想定の空欄試験を、空のTDでSBAだけを返す契約へ更新した。

## T5

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各614件が通過し、失敗とignoredは0件。LinuxのClippyも通過した。導入前はUnicode継続欄の打鍵がUnsupportedFeature。追加6件で局所有効幅、補助平面、Open・Pure・Only・Either、Field Exitの接尾部消去、Dupの区間別の返送単位、明示NUL、有効幅に基づく語送りとAIDを確認した。F10は両入口36件ずつで、Unicode区間の有効末尾とEBCDIC区間からの継続を区別した。

## T6

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各619件、LinuxのClippyが通過した。追加5件で、挿入と登録順・逆SBA、DeleteとBackspace、補助平面文字の完全な削除、満杯時の原値維持、Open・Pure・Only・Eitherの挿入を確認した。導入前に挿入と削除の公開試験2件がUnsupportedFeatureだった。F11ではACSを両入口18件ずつ駆動した。

## T7

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各620件、LinuxのClippyが通過した。公開TCPはUnicode継続欄の語送りで子へ移るカーソルを確認し、合成ホストとの全保存・消去・復帰後にNULを打鍵した。Enterの加工READとホストの生READで、両返信に共通する先頭のSBAとTDの長さ、空きの変換、明示NULをバイト単位で検証した。両OSでNode.jsのないPATHから再生プローブを起動し、保存・復帰後にUnicode子を打鍵し、全角Unicode文字を含むTDが一つ返ることを確認した（verification/t7-public-probe.json）。専用DSMとD9/70の残条件は正式検証の記録と移行台帳に残す。

## T8

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各621件、LinuxのClippyが通過した。修正前は先頭と子のU+FFFFが変更READから欠落した。修正後は全体保存・消去・復帰後に両方返り、子の後半列を指定したDeleteでその文字だけが消えた。ACSの別入口・両寸法で各6件を確認した（verification/acs-unicode-reserved-values.json）。

## 正式試験

Linuxは直列、Windowsネイティブは通常構成で全体を実行しました。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1242 | 1240 |
| workspaceのclient・printer featureと全ターゲット | 1592 | 1590 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 674 | 672 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ7010件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t7-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACS原典、両画面寸法・別入力の408件と520件の観測でFCWの受付・属性継承を照合 |
| AC2 | pass。語送りの区間・カーソル、MDT、Dup・Field Exit、自動進行・AIDの返信 |
| AC3 | pass。複合UnicodeのD9/54、UTF-16とEBCDIC、単一TD、固定幅READの拒否、返送上限 |
| AC4 | pass。全体・部分保存、復帰後の公開入力、逆SBA、保護・資源制限と拒否の原子性 |
| AC5 | pass。継続欄・語送りの公開TCPと、保存を含むNode.js無し再生を両OSで確認 |

専用DSMの現在のPUB400での発行は未確認です。通常のPUB400端末接続は前workで2回通過しています。D9/70の能力申告は親T10-18で追跡します。macOS実機は未確認です。

### 起動確認

```text
smoke: 20261119-native-tn5250-wrap-and-unicode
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
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check
{"version":1,"ok":true,"network":false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn5250_session_live.py
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/printer_session_probe --self-check
{"version":1,"ok":true,"loopback":true,"report":true,"reply_flushed":true,"closed":true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
{"version":1,"ok":true,"display":true,"printer":true,"trace":true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 12 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.725s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.067s

OK
....
----------------------------------------------------------------------
Ran 4 tests in 0.002s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```
