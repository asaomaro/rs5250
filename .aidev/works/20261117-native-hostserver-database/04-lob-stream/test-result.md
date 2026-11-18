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
