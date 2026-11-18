# 検証記録

## T1. 既存の厳密変換を用いる逐次デコーダー

LinuxとWindowsネイティブMSVCで同じ実装を確認しました。次の構成で失敗・ignored 0件、両OSのEBCDIC／hostserver client Clippyとhostserver client examples事前ビルド、リポジトリのfmt checkが成功しました。

| 対象 | 各OSの実行数 | バイナリー数 |
|---|---:|---:|
| EBCDIC 全ターゲット | 31 | 6 |
| hostserver default 全ターゲット | 544 | 60 |
| hostserver client 全ターゲット | 805 | 62 |
| 上記EBCDIC／hostserver clientのコンパイル済み試験、Node.js無し | 836 | 68 |

Linuxではhostserverのdefaultドキュメント49件、clientドキュメント63件も成功しました。Node.js無しの再実行はLinuxでは空ディレクトリー、WindowsではSystem32のみのPATHで、node/npm/npxの不在を確認しました。コンパイル済みテストを直接実行した記録です。

UTF-8、UTF-16両エンディアンと別名、SBCS、mixed／pure DBCSについて独立したバイト列を全単一分割点と1バイトずつで入力し、既存の一括変換と期待値の両方に照合しました。EOFの未完全文字とシフトは拒否しました。壊れた入力片と出力領域不足では、以前の状態と出力のcanaryを保ち、有効な入力で再試行できました。既存の割り当て観測器で逐次処理のヒープ確保0を確認しました。

UTF-8／UTF-16のcarry紛失、mixedのシフト持ち越しとEOF判定、容量検査より先のcommit、検証前のemit、walk中のヒープ確保をそれぞれ変異させ、対象回帰の実行時失敗を確認しました。すべての変異を元のバイト列へ戻した後で上の行列を実行しました。証跡は `verification/t1-linux.json`、`verification/t1-windows.json`、`verification/t1-mutations.json` です。

初回のClippyはテストの型表現の複雑さを指摘しました。テスト内の型別名で修正しました。Windowsでは一時検証ラッパーのステージ指定を修正してから再実行しました。最終チェックだけを表に集計しました。独立タスク点検は指摘0件です。

現段階では逐次変換の純粋契約を検証しました。LOC、TextReaderと実ホストの応答は後続で検証します。


## T2. Locatorの所有・世代・解放の台帳

LinuxとWindowsネイティブMSVCのhostserver全ターゲットでdefault各544件、client各811件が成功しました。hostserverのdefaultドキュメント各49件とclientドキュメント各69件も成功しました。コンパイル済みclientは各62バイナリー、各811件をNode.js無しで直接実行しました。すべて失敗・ignored 0件。両OSの例ビルド、client Clippy、整形検査も通過しました。

台帳は初回の登録が成立した時点で確保し、失敗した場合は一時確保分とtokenを解放します。実容量、保持lease、locator上限、先払いの走査、同一RPBでの有効なhandleとmarkerの重複、異なるRPBでの同数値を検査しました。入力と出力、実execution、別Database、親の失効と通常EOF、未確認のfreeと確認済みfreeを区別します。未確認のlocatorが残る場合は、旧statementのローカルslotが回収されても元のRPB番号が占有されます。確認済みfreeだけが世代を進めます。

最初の絞り込み試験は保持上限を作るfixtureに項目数0を渡したため1件失敗しました。実装のledger契約と同じ項目数1にし、試験の固定費を計算して再実行しました。上の件数は最終ソースの実行結果です。

独立タスク点検は指摘0件です。方向・親・execution、raw handleのスコープ、RPB非再利用、走査課金、解放前の遷移、世代、失敗時の台帳公開の10変更を個別に戻し、対象回帰の実行時失敗と元ソースへの完全復元を確認しました。証跡は `verification/t2-linux.json`、`verification/t2-windows.json`、`verification/t2-mutations.json` です。

このタスクは台帳内部と能力型までを検証しました。公開の入力取得、行からの出力能力、読み書き、free応答と親cleanupへの結線、実ホストは後続です。


## T3. 入力marker・SQL実行・取得行への結線

LinuxとWindowsネイティブMSVCのhostserver全ターゲットでdefault各544件、client各817件が成功しました。defaultドキュメント各49件、clientドキュメント各69件も成功しました。コンパイル済みclientをNode.js無しのPATHから各817件、各62バイナリーで実行し、両OSのclient examplesビルド、Clippy、整形検査を通過しました。失敗・ignored 0件です。

入力では要求を送らずに準備済みmarkerの能力を取得し、二つの符号付きhandleとscalarを事前にencodeしました。所有元・marker位置・会話の取り違え、期限切れ、重複、出力方向、Originalのhint不在を送信前に拒否し、次の実送信とpeerの要求番号で確認しました。実行返信が同じ入力LOC定義を返した場合は通過し、handleが変更された場合は既存台帳を入れ替えず診断とmetadataを保持して接続を閉じました。

出力では同じ返信内の二行と次のEOF返信を取得し、行・列の各能力が同じresultに残ることを確認しました。NULL、変換エラー、すでに閉鎖されたカーソルの行は操作能力を発行しません。件数上限、同じ返信内の重複、既存台帳へ追加する途中の枯渇は、診断と行を返し、台帳に新たなentryを残さず閉じました。

初回の試験はfixtureがmarker CP後の8byteを値と誤認して失敗しました。CPの長さ、header、indicator、値と末尾を個別に検査するよう修正しました。別の負例では失敗stageの診断がFailure本体へ移る既存契約へ期待位置を合わせました。R1のmust1は同じ入力LOC echoを拒否した点で、実装と正負のloopbackを修正後、R2は指摘0件です。

11件の意味変異は対象回帰の実行時失敗を確認し、元ソースへ完全復元してから最終行列を実行しました。証跡は `verification/t3-linux.json`、`verification/t3-windows.json`、`verification/t3-mutations.json` です。

実ホストのLOB読み書き・自由なhandle変更、結果のリモート解放、write前後のtransactionは後続です。ここで検証したhost応答は所有したループバックによるものです。


## T4. Locatorの長さと有界読み取り

Linux・WindowsネイティブMSVCのhostserver全ターゲット、default各544件、client各822件が成功しました。defaultドキュメント各49件、clientドキュメント各69件も成功しました。各OSでビルド済みclient 62本、822件をNode.js無しのPATHから直接実行しました。client examples、Clippy、fmt checkも成功し、失敗・ignored 0件です。

入力locatorの0x1816はcolumn無し、結果locatorは元のcolumnを1始まりのwire番号で送ります。BLOB/CLOBのbyte、DBCLOBの2byte単位、i32を超える64bit長さ報告と有界chunkを検査しました。UTF-8の途中で分かれたバイトを変換せず保持し、返信で要求した長さ未満でも、次位置が現在長に達するまで継続します。終了時の空DataとData欠落は実長と位置が一致する場合に通過し、元の返信所有者と同じbody backingを参照することをポインターで検証しました。

別Database・失効したresult・不一致のunit・ゼロ要求・signed32範囲外・byte cap超過は送信前に拒否しました。重複/未知CP、欠落/不正長、要求以上のData、現在長を越すData、終了前の進行0、長さ照会への非空Dataを診断保持と物理閉鎖付きで拒否しました。送信をpeerで確認した後の期限とfuture破棄も物理閉鎖を確認しました。結果の読み取りは実execution workへ加算されます。既知SQL拒否と未知状態を診断から区別し、無条件の再送は行いません。

独立点検は指摘0件です。単位、実executionカウンター、要求・現在長・進行、短readの終端、長さ照会、CPの重複/未知と診断保持の11変異を回帰の実行時失敗で捕捉し、完全復元後に行列を実行しました。証跡は `verification/t4-linux.json`、`verification/t4-windows.json`、`verification/t4-mutations.json` です。

これはループバックでの通常検証です。書き込み/切り詰め、freeとtransaction、逐次TextReader、実ホストとWindows SCSのフォーカスは未確認または後続です。


## T5. 入力Locatorの書き込みと長さ確認

LinuxとWindowsネイティブMSVCでhostserverのdefault各544件、client各827件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsをPATHから外し、各OSでclientテスト62本、827件を直接実行しました。client examplesのbuild、Clippy、fmt checkも成功しました。

独立したループバック要求で1817の切り詰めフラグ、signed handleとoffset、byte／graphicの要求単位、FFFF＋byte長付き本体、続く1816を照合しました。BLOBの初回書き込み・上書き・切り詰め・確認済み長さ位置への追記、CCSID37のCLOB、サロゲートペアを含む明示UTF16のDBCLOBを通しました。過大入力、単位不一致、別会話、ゼロ書き込み、混在・UTF8 CLOB、奇数byteと途中のサロゲート、UTF16以外のDBCLOBは送信前に拒否し、出力locatorの書き込みはcompile-failで確認しました。

不明または拒否されたwrite応答では長さ要求を送らず、返信診断を保持して接続を閉じました。ack後の長さ矛盾、SQL拒否、期限には成功済みwriteの診断を保持して閉鎖し、照会待ちのfuture破棄でもpeer側で閉鎖を確認しました。独立点検は指摘0件。10件の意味変異を実行時失敗で捕捉し、完全復元後に通常検証しました。証跡は `verification/t5-linux.json`、`verification/t5-windows.json`、`verification/t5-mutations.json` です。

ネイティブクライアントの新しい実ホスト書き込み、DBCLOB書き込みの実機結果、既存DBCLOB内の任意位置での文字境界、free・transactionは未確認です。


## T6. Locatorの明示解放と親の解放手順

LinuxとWindowsネイティブMSVCでhostserverのdefault各544件、client各832件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsをPATHから外して、各OSでclientテスト62本、832件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

ループバックで1819のORS80000000・RPB・符号付きhandleのみのparameterを照合しました。明示freeは選んだlocatorだけ、result closeは出力locator、statement closeは入力locatorを既存のdescriptor/RPB/保存結果より先に解放します。通常EOF後にも出力locatorを保持し、result close後の入力locatorを読み、statement close後は送信前に失効を返しました。capabilityを破棄してもclose_allが資源を回収し、別会話、既に解放済みのtoken、同じ元handleを持つ準備済みmarker、V6R1未満は送信前に拒否しました。

ホストが閉じたと確認したcursorの出力locatorに限り、1819のclass2/RC-816をKnownGoneとして記録しました。生きたcursorの同応答と、閉鎖後でも別の拒否は未解決として会話を閉じます。先行freeの肯定応答のあと、未知CPを含む次stepで失敗した場合、先行応答、失敗側の診断、未着手手順と未回収資源を保持し、peerのEOFを確認しました。独立点検R1の再発行指摘1件は修正し、R2は指摘0件。8件の意味変異を実行時失敗で捕捉し、完全復元後に行列を実行しました。証跡は `verification/t6-linux.json`、`verification/t6-windows.json`、`verification/t6-mutations.json` です。

実ホストでの根拠はSourceの条件付き観測F30/F31/F33です。ネイティブのfreeと、ホスト自身が閉じたcursorの同じ応答、V6R1未満での親とlocatorの動作は新たに実機確認していません。


## T7. 逐次文字読み取り

LinuxとWindowsネイティブMSVCでEBCDIC各32件、hostserverのdefault各544件、client各836件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで両パッケージのテスト68本、868件を各OSで直接再実行しました。client examples、各パッケージのClippy、fmt checkも成功しました。

CLOBのUTF-8/SBCS/mixed EBCDICと、DBCLOBの明示UTF-16/pure DBCSを検査しました。UTF-8が3片、サロゲートペアが2片、シフトとDBCS対が複数片に分かれるTCP返信で、文字が出ない片もraw位置は進み、現在長に達し、変換状態が閉じたときだけ終了しました。終端後の呼び出し、単位違い、BLOBと未対応CCSID、別会話、親解放後から追加要求が出ないことを確認しました。入力の未知CCSID拒否の初稿fixtureは65535でbinary扱いだったため、明示819を使うfixtureへ訂正しました。

未完文字・未完シフトはraw応答の診断を残し、readerを終了させても別のraw照会は可能です。受信後のUTF-8出力サイズ上限超過は診断を保持して実socketを閉じ、DB所有中にpeerでEOFを観測しました。独立点検R1の1件を修正し、R2は指摘0件。8件の意味変異で実行時失敗を確認し、完全復元後に通常検証しました。証跡は `verification/t7-linux.json`、`verification/t7-windows.json`、`verification/t7-mutations.json` です。

変換結果は合成peerとdecoderの証拠です。現ホストへのnative TextReader、別実機のCCSID、トランザクション境界でのLOCの継続は未確認です。


## 子04の正式テスト

| 構成 | Linux 合格 / テストバイナリー数 | Windows MSVC 合格 / テストバイナリー数 |
|---|---:|---:|
| workspace default / all-targets | 988 / 106 | 987 / 106 |
| workspace client / all-targets | 1280 / 108 | 1279 / 108 |
| hostserver defaultドキュメント | 49 / 1 | 49 / 1 |
| コンパイル済みhostserver client・Node.js無し | 836 / 62 | 836 / 62 |

オフライン固定依存のworkspace build、SCSとhostserver clientのexamples、workspace client Clippy、fmt checkも成功しました。全構成の失敗とignoredは0件です。OS間でdefault/clientのテスト名と出現回数を照合し、既存のUnix限定シンボリックリンク検証だけがLinuxに1件あります。工程の合格件数6206は両OSのdefault、client、Node.js無し再実行の合計です。検証構成間の同じケースを含みます。

証跡は `verification/formal-linux.json`、`verification/formal-windows.json`、`verification/formal-platform-difference.json` です。

## 受け入れ基準ごとの判定

| 基準 | 子04の確認範囲 |
|---|---|
| AC1 | 親と種類・marker／column・世代を照合する新規Rust APIを確認。Node設定を取り込む経路は追加していません |
| AC2 | 03のprepare／execute／next／fetchをworkspace回帰で確認。SQLの統合・実機対照は親で行います |
| AC3 | strict変換を共有する有界なraw／textと、UTF／EBCDIC／graphic単位の条件を確認 |
| AC4 | 入出力LOCの発行、短readと終端、入力write・truncate、free／親失効、部分失敗を合成要求とTCP peerで確認 |
| AC5 | LOCの送信後失敗・期限・明示解放を確認。commit／rollback／取消は05へ引き継ぎます |
| AC6 | 実容量、診断への同一backing、同じ絶対期限と操作予算、秘密を暗黙表示しない型、Node無しの再実行を確認 |
| AC7 | 両OSの検証と既存起動を確認。native実ホストと公開検証ツールは06と親へ引き継ぎます |

## 失敗の証跡

この正式ラウンドでは失敗が発生していない。

## 起動確認（smoke）

変更はRustライブラリーAPIです。既存5本を使い、SQL probeのコマンドライン入口は06で追加します。Linuxで専用Xvfbを使いました。

```text
smoke: 20261117-native-hostserver-database/04-lob-stream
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
Ran 21 tests in 1.651s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## 未検証の穴

Sourceでは条件付きの実機観測があり、nativeは合成peerで検証しました。nativeの実機LOC、transactionや取消を組み合わせた寿命、Windows GUIのSCSフォーカス、macOS、IME／OS clipboard／実印刷はこの子で未確認です。自動テストのignored件数には環境範囲を加算していません。

## T8. 書き込み応答に付く空の拡張結果

親の実機統合で観測した `0x1817` の空 `0x380e` を合成peerから返しました。修正前は長さ取得に進まず、`LobWrite`・`ReplyReceived`・`UnsupportedCapability` で会話が閉じました。修正後は別の `0x1816` で長さを確認できました。本文付き、重複、未知CPまたはSQL拒否には長さ要求を送らないことも確認しました。実機に観測した書き込み応答を、コンパイル済みprobeの合成peerにも反映しました。

```text
test client::database::lob_tests::write_ack_with_empty_extended_result_confirms_length ... FAILED
called `Result::unwrap()` on an `Err` value: LobWriteFailure { failure: DatabaseFailure { cause: Local(UnsupportedCapability), phase: DatabaseExchange, stage: LobWrite, delivery: ReplyReceived, completion: Unknown, completed_exchanges: 0, cleanup: CleanupOutcome { local_closed: true, remote: Unknown }, state: Closed, .. }, acknowledged: false, .. }
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 244 filtered out
```

LinuxとWindowsネイティブMSVCでLOB試験各20件、Node.js無しでコンパイル済みprobeの合成TCP試験各12件が成功しました。client examplesのビルド、Clippy、fmt check、独立点検が通過しました。証跡は `verification/t8-linux.json` と `verification/t8-windows.json` です。


## 差し戻し後の正式テスト

| 構成 | Linux 合格 / テストバイナリー数 | Windows MSVC 合格 / テストバイナリー数 |
|---|---:|---:|
| workspace default / all-targets | 988 / 106 | 987 / 106 |
| workspace client / all-targets | 1320 / 109 | 1319 / 109 |
| hostserver defaultドキュメント | 49 / 1 | 49 / 1 |
| コンパイル済みhostserver client・Node.js無し | 876 / 63 | 876 / 63 |

オフライン固定依存のworkspace build、SCSとhostserver clientのexamples、workspace client Clippy、fmt checkが成功しました。全構成の失敗とignoredは0件です。OS間でdefault/clientのテスト名と出現回数を照合しました。既存のUnix限定シンボリックリンク検証はLinuxで1件実行しました。工程の合格件数6366は、両OSのdefault、client、Node.js無し再実行の合計です。同じ試験を構成ごとに数えています。

証跡は `verification/formal-r2-linux.json`、`verification/formal-r2-windows.json`、`verification/formal-r2-platform-difference.json` です。

## 受け入れ基準ごとの判定

| 基準 | 差し戻し後の確認 |
|---|---|
| AC1–AC3 | 公開API、通常SQL、型、既存機能を両OSのworkspace回帰で確認 |
| AC4 | 書き込みの空CPと、本文付き・重複の反証を確認。両OSの実ホストで入力・出力LOB各2回 |
| AC5 | 一時表・取消と部分結果を閉じた合成peerで再確認し、実ホストでの効果は親が検証 |
| AC6 | 写像と予算を保持し、長さ確認まで応答を検査。両OSでNode.js無しの再実行 |
| AC7 | Linuxの起動回帰、Windowsのネイティブ合成peer、親の統合記録への反映 |

## 失敗の証跡

この正式ラウンドは失敗0件です。

## 起動確認（smoke）

公開した8コマンドを専用Linux Xvfbで実行しました。

```text
smoke: 20261117-native-hostserver-database/04-lob-stream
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
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 6, "cancel_cases": 2, "passed": 12, "nodefree_child": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 8 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.868s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.042s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## 未確認範囲

native実ホストのrollbackによるlogged表の復元と取消による処理中断・副作用は未確認です。実機対照は権限と所有が確認できる固定シナリオへ限定します。Windows GUIのSCSフォーカス、macOS、IME、OS clipboard、実印刷も未確認です。これらはテスト実行時のignored件数に含めていません。
