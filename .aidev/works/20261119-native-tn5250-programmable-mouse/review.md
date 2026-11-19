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

### 実装全体の横断点検

CHECK: ok
FINDINGS: 0

操作IDと第一位置を入力、施錠解除、期限、READとネットワーク保存の境界まで追った。背景罫線とマーカーの所有、候補と版の並び、表示文脈が変わる際の取消に未解消指摘はなかった。

## 正式レビュー R1

対象は `c3878d4..0d07be2` と正式試験の結果。must 1、should 0、nit 0。

- [must] Telnetレコードモードを抜けたとき、既存の終了処理は期限と未完の組を消すが、ロック中の予約を残す。再交渉後のREADと鍵盤解除で旧画面のポインターAIDが送られる。旧画面の予約を取消し、次のREADを公開TCPで検証する（`crates/tn5250/src/session/conversation.rs` のRecordMode、`crates/tn5250/src/datastream/input/dispatch.rs` の取消処理）。

### T8

CHECK: ok
FINDINGS: 0

BINARY再交渉で失効する入力を、未送出のロック予約と期限後のREAD待ちの両経路で確認した。既に発行した配送結果とホストが復帰したAIDを区別した。
