# テスト結果 — Databaseのtransactionと取消

## T1. 型付き設定と初回接続

LinuxとWindowsネイティブMSVCのhostserver default各544件、client各837件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHでclientの62本、837件を各OSで再実行しました。client examples、Clippy、fmt checkも成功しました。

TCPループバックで5種類の分離レベルと自動コミットのON/OFFを独立に組み合わせ、0x380eのparser値、0x3824とtrue-auto mode2宣言、合意済みAPI値を照合しました。要求した分離レベルと最終属性が不一致のときは、先行する属性設定の応答を数え、取得済み診断を保持して接続を閉じます。自動コミットは先行した確認済み要求に基づき、最終属性にないechoを想定しません。

独立点検指摘0件。自動コミットの強制、分離レベル値、最終属性の照合、見せる設定値の4変異を実行時失敗で検出し、復元後に全試験を実行しました。証跡は `verification/t1-linux.json`、`verification/t1-windows.json`、`verification/t1-mutations.json` です。実ホストでの設定変更と境界動作は未確認です。
