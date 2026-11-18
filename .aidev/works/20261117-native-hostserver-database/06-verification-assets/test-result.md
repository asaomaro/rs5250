# テスト結果 — Databaseの検証資産

## T1. 専用検証コマンドの入力と起動前検査

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各873件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、873件を直接実行しました。client examples、Clippy、fmt checkが成功しました。コンパイル済みSQL検証コマンドの `--self-check` と閉じた入力の拒否も両OSで確認しました。

シナリオ、バージョン、必須フィールド、認証コンテナ、入力上限1,048,576バイト、SQL操作のタイムアウトを接続の準備前に検査します。入力上限のちょうど内側に収まる有効な入力と、その1バイト超過を確認しました。重複キー、バージョン、タイムアウト、nullの認証要素と入力上限の5変異を実行時失敗で捕捉し、完全復元しました。独立点検は指摘0件です。証跡は `verification/t1-linux.json`、`verification/t1-windows.json`、`verification/t1-mutations.json` です。

このタスクでread_onlyの接続は認証とSQL属性の初期化段階でローカル終了し、scenario_unavailableを返します。SQLの実行はT2以降、実ホストの検証は親の統合で行います。
