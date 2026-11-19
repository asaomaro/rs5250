# レビュー — TN5250継続欄の操作

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

定義順と物理位置、既存の候補選択、End後のカーソル補正と予算を独立点検した。ACSではOnlyとDBCS側のEitherの空の末尾はガードの次に着地し、SI補正の比較は起点欄の末尾を使うことを確認した（F2）。

### T2 R1・R2

CHECK: ok
FINDINGS: 0

SBCSの書き戻し範囲、逆SBAの情報保持、MDT、完了後の移動とF11の再SFを独立点検した。

### T3 R1

CHECK: ok
FINDINGS: 0

Openの区間で文字と制御桁の再配置、EOF境界の補完、宣言幅と最大返送長、F12の保護の再判定、区間外への書き込みと作業上限を独立点検した。

### T4 R1

CHECK: ok
FINDINGS: 0

Only・Pure・Eitherの物理ガードと入力モード、論理順、SBCSと共有した挿入での物理比較、返信と予算を独立点検した。

### T5 R1

CHECK: ok
FINDINGS: 0

継続欄の消去対象と共同予算、カーソルとMDT、Field+・Field−・Dup・Field Mark、DBCSのHome補正を原典と照合した。

### T6 R1

CHECK: ok
FINDINGS: 0

公開TCPのホスト待受・版の確定、READワイヤと復帰、再生のExpectWrite、既存の選択欄操作と両OSの検証を独立点検した。
