# レビュー — TN5250拡張書き込みと能力申告

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

EBCDICの欄選択と容量・sense、Full UnicodeでのSO/SI、Transparent Dataの共通処理を独立点検した。

### T2 R1

CHECK: ok
FINDINGS: 0

CCSIDの優先、コード単位数と表示幅、既存の構造エラーとプロトコルsenseの区別、欄の保持を点検した。

### T3 R1

CHECK: ok
FINDINGS: 0

D9/70の8件の追加実測、申告に使うビットの境界、既存D9/72試験と親タスクを点検した。

### T4 R1

CHECK: ok
FINDINGS: 0

公開TCPの照会、書き込み、否定応答、継続READと、両書き込み形の再生・保存復帰を点検した。

### タスク横断点検

CHECK: ok
FINDINGS: 0

WTDの否定応答と原子性、EBCDICとUnicodeの物理範囲、公開表示、D9/70の申告境界を横断確認した。

## 正式レビュー

対象は `a7bfc3e..cbccfd2` と正式検証の記録です。5件すべての受け入れ基準に設計とタスクが対応しました。通常欄へのD9/54と既存の生バイト・保存・表示処理、D9/70〜72の現行申告、関連する親タスクを独立点検しました。未解消はmust、should、nitとも0件です。
