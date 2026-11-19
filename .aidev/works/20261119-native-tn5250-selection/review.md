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
