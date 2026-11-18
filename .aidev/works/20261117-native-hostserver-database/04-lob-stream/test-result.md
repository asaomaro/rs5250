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
