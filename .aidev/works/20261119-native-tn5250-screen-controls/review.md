# 点検 — TN5250の画面印刷と拡張画面制御

## タスク点検

### T1

CHECK: ok
FINDINGS: 0

行0・内部・最終行、NLSと罫線の順、物理位置と複合GUIの合成、両パスの長さを独立点検した。

### T2

CHECK: ok
FINDINGS: 0

窓向けWECの入力と次の画面READの境界、画面復帰と不正な桁指定の原子性を独立点検した。

### T3 R1・R2

CHECK: ok
FINDINGS: 0

焦点の所有、継続欄、属性桁と公開マスクを点検した。R2で通常画面の欄検査を共有した後の作業予算を確認した。

### T4

CHECK: ok
FINDINGS: 0

公開カレットと向き移動、WECのICの前後、フォーマット解除と復帰の境界を独立点検した。

### T5

CHECK: ok
FINDINGS: 0

全・部分復帰の欄参照とアンカー検証、作業予算、SysReqの出入りを独立点検した。

### T6

CHECK: ok
FINDINGS: 0

TCPでの画面版とACK、ホストの全返信、Node.jsを外した再生の終端と公開文書を独立点検した。

### タスク横断

CHECK: ok
FINDINGS: 0

表示と画面READが共有する属性境界、元の物理面と罫線の所有、WEC・復帰・SysReqとカーソルの寿命を横断点検した。

## 正式レビュー R1

- [must] 非表示I/O強調欄の手前または直後の空き桁で欄が選択されない。ACSのマウスとICでは選択して欄頭を非表示にする。保存のアンカー検証にも同じ境界が必要。 — 根拠: `highlight.rs::at`、`saved/highlight.rs::includes_anchor`、F14 [conv:-]
- [must] 画面境界にある非表示I/O欄から左右に移動すると折り返し先が1桁ずれる。ACSでは左端近傍からN−2、右端近傍から2へ移る。 — 根拠: `input/navigation.rs::direction`、F14 [conv:-]

試験記録の延べ7,274件、罫線返信と計数／出力、秘匿、WECと後続READ、SysReq、保存拡張の原子的拒否、能力申告と合成・実機の検証範囲も独立点検した。

### T7

CHECK: ok
FINDINGS: 0

隣接セルを選べる条件と前後の優先、全・部分保存のアンカー、横の折り返しを独立点検した。
