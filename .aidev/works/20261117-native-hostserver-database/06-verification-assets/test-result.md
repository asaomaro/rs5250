# テスト結果 — Databaseの検証資産

## T1. 専用検証コマンドの入力と起動前検査

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各873件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、873件を直接実行しました。client examples、Clippy、fmt checkが成功しました。コンパイル済みSQL検証コマンドの `--self-check` と閉じた入力の拒否も両OSで確認しました。

シナリオ、バージョン、必須フィールド、認証コンテナ、入力上限1,048,576バイト、SQL操作のタイムアウトを接続の準備前に検査します。入力上限のちょうど内側に収まる有効な入力と、その1バイト超過を確認しました。重複キー、バージョン、タイムアウト、nullの認証要素と入力上限の5変異を実行時失敗で捕捉し、完全復元しました。独立点検は指摘0件です。証跡は `verification/t1-linux.json`、`verification/t1-windows.json`、`verification/t1-mutations.json` です。

このタスクでread_onlyの接続は認証とSQL属性の初期化段階でローカル終了し、scenario_unavailableを返します。SQLの実行はT2以降、実ホストの検証は親の統合で行います。


## T2. 固定のread-only SQLと型付き結果

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各873件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、873件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

両OSのコンパイル済み検証コマンドを、同じOSの閉じた合成TCP peerで実行しました。準備済みの整数markerに符号付き32bitの下限と別の値を渡して一つの文を再利用し、終端と同じフレームに入った1行を確認しました。別の固定queryでNULL、負の小数の精度とscale、文字を検査しました。全3操作の確認と終了を受信し、値が不一致のケースでは先に確定した2操作を保持して、その時点で接続を閉じました。

末尾行の破棄、型検査の省略、marker値の変更、解放前の再利用という4変異を合成peerが検出し、ソースを完全復元しました。独立点検は指摘0件です。証跡は `verification/t2-linux.json`、`verification/t2-windows.json`、`verification/t2-mutations.json` です。実ホスト上でのこのコマンドの実行は親の統合に残ります。
