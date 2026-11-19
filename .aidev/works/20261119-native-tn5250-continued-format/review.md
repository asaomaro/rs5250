# レビュー — TN5250継続欄の定義とホスト入出力

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

新規定義と再利用、独立欄が入る鎖、初期FFW・DBCS継承、WTDのsense、FormatTableの未完状態を独立点検した。

### T2 R1

CHECK: ok
FINDINGS: 0

通常とGUI混成の列、最初のSBA・区間幅・末尾NUL、DBCSの最終結合、WCCの子への消去とMDTを独立点検した。

### T3 R1

CHECK: ok
FINDINGS: 0

区間の容量計画とSBA、SO/SI・NUL補完、消去の開始、本文が収まらないときの否定を独立点検した。

### T4 R1

CHECK: ok
FINDINGS: 0

未完の受付状態、復帰前の順序検査、部分復帰とSysReq中の入出力側の所有を独立点検した。

### T5 R1

CHECK: ok
FINDINGS: 0

公開TCPのSBAとREAD、再生の両端、利用文書と親タスクの追跡を独立点検した。

### タスク横断点検

CHECK: ok
FINDINGS: 0

登録順と所有、READとD9/54の容量、WCC・保存・復帰の原子性、公開TCPと再生を横断点検した。

## 正式レビュー R1

- [must] CCSID 37で続く区間のDBCSロールをWCCとD9/54が落とす。ACSのFull UnicodeとCCSID 939の差を両画面寸法で再現した — 根拠: datastream/control.rs の erase_segment、ACS PS5250.eraseField_Work [conv:measurement-sanity]

### T6 R1 タスク点検

CHECK: ok
FINDINGS: 0

WCCとD9/54の消去入口、先頭と後続の違い、既存の欄種、両OSの回帰範囲を独立点検した。

### タスク横断点検 R2

CHECK: ok
FINDINGS: 0

F17の消去条件と既存READ・D9/54・保存・公開表示の入口を横断点検した。

## 正式レビュー R2

対象は `87f66a0..1c95f54` と正式検証の記録。5件の基準に対応し、登録・入出力・復帰・公開利用と、既存の標準欄および拡張欄への影響を独立点検した。未解消はmust、should、nitとも0件。
