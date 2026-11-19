# レビュー — TN5250のプログラマブルマウス

## タスク点検ログ

### T1

CHECK: ok
FINDINGS: 0

定義表への受付・置換・解除、予約値と範囲、拒否前後の値、WTD境界とクリア処理、Ledgerの上限を独立点検した。FCW 0x8Aは実際に使うT3で実装する。

### T2 R1

CHECK: findings
FINDINGS: 1

- [must] マーカーを最終行以外の右端に表示すると、右辺が次行の先頭に描かれる。同じ行の境界で右辺を確定する [conv:-]

### T2 R2

CHECK: ok
FINDINGS: 0

F10の測定と右端の回帰を追加し、ホスト罫線・別行・返信位置を保持する修正を独立確認した。

### T3

CHECK: ok
FINDINGS: 0

無修飾左とShiftの分岐、FCW 0x8A、選択欄・バーの既存編集、必須埋めと窓、エラーの解除、自動AIDと表示カーソルの時点の違いを独立点検した。

### T4 R1

CHECK: findings
FINDINGS: 1

- [should] ロック中の入力予約と、通常のAID配送の待機receiptが返る時点の契約を明確にする [conv:-]

### T4 R2

CHECK: ok
FINDINGS: 0

物理操作の受理とAID配送の待機を文書化した。独立再確認では解除時に先行AIDを保持する分岐、操作ID、各READの一回性を確認した。

### T5

CHECK: ok
FINDINGS: 0

定義を差し替える競合、再生の仮想時間、タイマーと通信期限の所有、保留を復元しない経路を独立点検した。

### T6

CHECK: ok
FINDINGS: 0

保存拡張の境界・順序・重複、旧文脈の操作の破棄、確定済みAIDの再送一回、SysReqとネットワーク復帰の差を独立点検した。

### T7

CHECK: ok
FINDINGS: 0

公開TCPの版と応答、Node.jsなしの復帰再生、利用文書の条件と残件を独立点検した。
