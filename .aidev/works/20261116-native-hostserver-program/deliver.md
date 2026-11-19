# 着地 — ネイティブのIBM iプログラム呼び出し

5つの子作業をそれぞれローカルで実装・検証・レビューし、hostserver台帳のT4を完了しました。公開入口は `CommandClient` とネイティブのプログラム記述、PCML、コマンド、メッセージです。SQL workflow・QGY・spoolの各作業は同じ認証済み接続とプログラム呼び出しを利用できます。

現行ソース `9b02c7e` でLinux・Windowsの正式試験が延べ7,606件通過し、失敗とignoredは0件でした。Node.js無し環境でhostserverのコンパイル済み試験を両OS各63本実行し、Windowsのネイティブ起動と終了を5ケース確認しました。実機の読み取り専用経路は両OS各2回、Sourceと専有QTEMPの結果は `test-result.md` と `verification/` に記録しました。型付きCLの既知拒否後に接続を再利用できました。

Windowsの物理デスクトップによるSCS操作は移行T5に残します。型付きCLでの業務成功、実機TLS、macOS、OSのIME・クリップボード・印刷は未確認です。リモートが未設定のためローカルに着地しました。移行終了時に履歴をまとめてpushする方針です。
