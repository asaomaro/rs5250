# 点検 — TN5250拡張選択欄

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

内部と公開の記憶量、候補複製の制限、公開添字とダミー除外、非表示セルの参照を独立点検した。

### T2 R1

CHECK: findings
FINDINGS: 1

- [should] 候補配列の確保前にRetainedと共通欄件数を検査する。借用で形・件数・物理位置を計算し、置換後の予算を確認してから割り当てるよう修正した。［conv:-］

### T2 R2

CHECK: ok
FINDINGS: 0

借用の形検査と保持の事前検査、共通の欄件数、F17の寸法差、除去と失敗候補の原子性を確認した。

### T3 R1

CHECK: ok
FINDINGS: 0

窓と共用した物理書き込み、秘匿、付属の位置、描画コスト、DDSとボタン枠の所有、F18のCCSID差を確認した。

### T4 R1・R2

CHECK: ok
FINDINGS: 0

通常と選択の入力ガード、版の拒否、フォーカス、矢印、付属バーをR1で確認。私有のホストAIDを既存の保留から送る修正をR2で点検した。

### T5 R1

CHECK: ok
FINDINGS: 0

混成READの順序とSBA探索、付属バーの読み出し、送信成功前の状態、WCCのMDT解除を確認した。

### T6 R1

CHECK: ok
FINDINGS: 0

混成順の保存、借用での形・件数・予算検査、現役欄の再描画、SysReq・WECとホスト指定保留AIDの所有を確認した。

### T7 R1

CHECK: ok
FINDINGS: 0

公開セッションのTCP整形と期限、混成READの比較、自己保存、版の拒否、公開再生と文書の範囲を確認した。


## 対抗レビュー R1

対象は `5a9dd69..bd3a0ff`。返信の二段階生成、公開本文と添字、保持予算、閉じたN5SF末尾、SysReq/WEC、退役欄、罫線合成、証拠の範囲を独立点検した。must 2件、shouldとnitは0件。

- [must] メニュー区切り行が受信時の宣言範囲に含まれていない。最下行に一行メニューと区切りを置くと、親側の合成ACSは0x10050112、Rustは受理した。物理描画の行と、受理に必要な宣言範囲を個別に検査する。根拠 `selection/wire.rs::Definition::layout` と `selection/paint.rs::draw`。［conv:-］
- [must] Erase Inputが標準欄だけを処理し、選択欄のREAD値が残る。ACSの `ENPTUI5250::processEraseInputKey` と `ENPTUISelectionField::processEraseInputKey` は現役欄を解除して再描画する。根拠 `input/dispatch.rs::input_inner`、`input/edit.rs::erase`。［conv:-］

### T8 R1

CHECK: ok
FINDINGS: 0

F24の宣言終端、区切りの実描画、境界の回帰試験を独立点検した。

### T9 R1

CHECK: ok
FINDINGS: 0

標準欄の既存経路、全現役欄とMDT、Home移動の前の自動AID、SysReq前後の所有を独立点検した。

## 正式レビュー R2

対象は `5a9dd69..51fc5b5` と正式検証R2の記録です。設計・タスク・結果を照合し、五つの受け入れ基準のcoverageに欠落は0件です。R1のメニュー長方形とErase Inputの2件をそれぞれT8とT9で修正し、独立レビューで再確認しました。未解消はmust、should、nitとも0件です。
