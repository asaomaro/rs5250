# テスト結果 — Databaseの検証資産

## T1. 専用検証コマンドの入力と起動前検査

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各873件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、873件を直接実行しました。client examples、Clippy、fmt checkが成功しました。コンパイル済みSQL検証コマンドの `--self-check` と閉じた入力の拒否も両OSで確認しました。

シナリオ、バージョン、必須フィールド、認証コンテナ、入力上限1,048,576バイト、SQL操作のタイムアウトを接続の準備前に検査します。入力上限のちょうど内側に収まる有効な入力と、その1バイト超過を確認しました。重複キー、バージョン、タイムアウト、nullの認証要素と入力上限の5変異を実行時失敗で捕捉し、完全復元しました。独立点検は指摘0件です。証跡は `verification/t1-linux.json`、`verification/t1-windows.json`、`verification/t1-mutations.json` です。

このタスクでread_onlyの接続は認証とSQL属性の初期化段階でローカル終了し、scenario_unavailableを返します。SQLの実行はT2以降、実ホストの検証は親の統合で行います。


## T2. 固定のread-only SQLと型付き結果

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各873件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、873件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

両OSのコンパイル済み検証コマンドを、同じOSの閉じた合成TCP peerで実行しました。準備済みの整数markerに符号付き32bitの下限と別の値を渡して一つの文を再利用し、終端と同じフレームに入った1行を確認しました。別の固定queryでNULL、負の小数の精度とscale、文字を検査しました。全3操作の確認と終了を受信し、値が不一致のケースでは先に確定した2操作を保持して、その時点で接続を閉じました。

末尾行の破棄、型検査の省略、marker値の変更、解放前の再利用という4変異を合成peerが検出し、ソースを完全復元しました。独立点検は指摘0件です。証跡は `verification/t2-linux.json`、`verification/t2-windows.json`、`verification/t2-mutations.json` です。実ホスト上でのこのコマンドの実行は親の統合に残ります。


## T3. BLOBとSBCS CLOBの固定検証

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各874件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、874件を直接実行しました。client examples、Clippy、fmt checkも成功しました。両OSでコンパイル済みコマンドを使ったread-only二件とLOB二件のループバックが通りました。

明示したLOBしきい値1を初期属性要求に載せ、出力BLOBとCLOBを型で照合しました。BLOBの分割バイトとCLOBの逐次テキストを比較しました。入力locatorでは初回書き込み、途中上書き、切り詰め後のバイトと長さ、SQLへのbind、解放後の失効を検査しました。出力バイトが不一致のケースは後続要求を送らず閉じました。しきい値、上書き位置、切り詰め長、内容比較、解放の5変異で試験が失敗し、ソースを完全復元しました。

独立点検は指摘0件です。証跡は `verification/t3-linux.json`、`verification/t3-windows.json`、`verification/t3-mutations.json` です。しきい値を指定したnativeの実ホスト動作は親の統合に残ります。


## T4. 専有一時表と独立した取消

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各875件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、875件を直接実行しました。client examples、Clippy、fmt checkも成功しました。コンパイル済みSQLコマンドの合成TCP peer検証は両OSで各10件です。

作成応答を確認した同一会話でのみ、固定のQTEMP一時表に書き込み、コミット、ロールバック、自動コミットへの設定変更と削除を実行しました。元のSourceで行が保持されたF21の条件を固定し、rollbackでlogged表が復元する保証には広げていません。作成応答を失った例では、他の要求を出さずremote_unknownを返しました。主または後続に矛盾するSQLCAがある場合、既知の削除応答は保持し、表の不在は未確認としました。

取消は別途認証した同じクライアントのDatabase接続で、初回に確認した対象jobに送ります。制御受理・拒否、元のSQLの完了、終了時のDeliveryを個別に確認しました。対象と制御の認証要素は個別に受理します。実ホストの処理中断は未確認です。

独立点検の初回指摘1件を修正し、再点検は指摘0件でした。未確認の作成、境界の識別、診断の不一致と矛盾、取消拒否のDelivery、元SQL結果の7変異で実行時失敗を確認し、ソースは完全復元しました。証跡は `verification/t4-linux.json`、`verification/t4-windows.json`、`verification/t4-mutations.json` です。


## T5. 同じOSで管理する検証ハーネス

LinuxとWindowsネイティブでNode.jsをPATHから外し、既存Programハーネス21件、SQLハーネス8件、コンパイル済みRust例を起動する合成TCP peer 10件を各OSで確認しました。RustのバイナリはT4のものを使いました。SQLの各シナリオを同じ実行経路に通し、不明な応答や期限切れの後には新しい試行を始めないことも確認しました。

実行形式の確認、取消専用の認証入力、後続試行の停止、可変バッファの消去、標準エラーに現れた秘密の5変異を実行時に検出し、ソースを完全復元しました。独立点検は指摘0件です。証跡は `verification/t5-linux.json`、`verification/t5-windows.json`、`verification/t5-mutations.json` です。実ホストは親の統合で検証します。


## T6. 失敗語彙、出力境界と確認済み操作

Rustの失敗コード・phase・delivery・シナリオ・入出力上限をハーネスと照合しました。LinuxとWindowsネイティブで、Node.jsの無いPATHからProgramハーネス21件、SQLハーネス11件と合成TCP peer 12件が各OSで通過しました。RustのバイナリはT4のものを使用しました。合成peerが一時表の作成または削除を肯定した後の解放応答を送らない2ケースを追加し、先に確認した状態と未完了の操作数を別々に返すことを確認しました。

重複JSONキー、上限とその1バイト超過、負数と真偽値の操作数、終了コードとの不一致、秘密が混入した不正UTF-8の発行拒否を確認しました。正当な作成確認を捨てる変更、操作数と状態の照合省略、重複キーの許容、終了照合の省略、容量上限の変更を検出し、該当ソースを完全復元しました。独立点検1件は修正後に再点検し、指摘0件です。証跡は `verification/t6-linux.json`、`verification/t6-windows.json`、`verification/t6-mutations.json` です。


## T7. 公開手順と起動検証

Linuxでは固定オフライン依存でworkspace、SCS examples、hostserver client examplesを事前ビルドし、専用Xvfbでaidev smokeの8コマンドが通過しました。WindowsはネイティブMSVCでclient examplesを事前ビルドし、Node.jsをPATHから外した状態でSQL self-check、Programの21件、SQLハーネスの11件、合成TCPの12件を確認しました。独立点検の指摘に従ってトランザクション前の資源解放を文書に記載し、再点検は指摘0件でした。

Pythonは通常検証と実ホスト検証のツールです。子の確認には実ホストを使いませんでした。結果は `verification/t7-linux.json`、`verification/t7-windows.json` に記録しました。
