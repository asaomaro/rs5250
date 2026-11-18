# 決定事項 — Databaseの検証資産

## D1. 検証入力と出力の限界を接続前に確定する

親design「検証」・research A7/A10に従って、既存の検証コマンドの設定、秘密所有者、入力と出力の共通上限を使う。シナリオと入力フィールドを列挙し、タイムアウトの上限を検査する。各シナリオの出力は固定語彙と検査済み件数で持つ。実際の認証情報、SQL本文、返却セル、診断テキストは暗黙出力しない。


## D2. read-only検証の入力と結果を固定する

F19/F27/F37を根拠に、固定statementに異なる整数markerを束縛し、終端フレームの行も含めて実値を確認する。NULL、DECIMAL、VARCHARは別の定数queryで区別する。結果を閉じてから同じstatementを再利用し、送信と受信を確認できた操作の件数だけを返す。不一致時はそこで接続を閉じ、後続要求や本文の出力を行わない。


## D3. LOB probeで実測条件のしきい値を明示する

ACSのAS400JDBCConnectionImpl.setServerAttributesとDBSQLAttributesDS.setLOBFieldThreshold、F17/F25/F60に基づき、初期のDB属性要求に既存のLobThresholdを追加できるようにする。固定LOBシナリオは1バイトを宣言する。公開optionsで範囲を検査し、同じ最大値を既存wire codecと共有する。

出力は行のBLOB/CLOB分類と各locatorの取得、入力はmarkerの分類から確認する。分割した比較、書き込み確認、切り詰め、値をbindしたSQLと解放を一つの所有会話で検査する。ログと結果文書には確認件数だけを出す。
