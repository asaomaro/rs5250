# レビュー記録

## tasks独立点検

- R1 delegated: CHECK: ok / FINDINGS: 0。tasks.mdだけの内部一貫性を別contextで点検し、上流元文書/リポジトリ実装/一次照合を委譲していない
- root: 親T4/C8/C9のscopeと7taskの対象・依存・AC、grammar/compile/input/返却の検査時点、offsetfrom ancestorとint値ref、raw/typed atomic結果、能力/予算/guard/取消、通常peerと親liveの分担を照合した。coverage --strictはfamily AC7/7、struct/cover gaps0。AC7の親統合/子05を本子完了へ読み替えない
- root: D3のowned XML保持容量はT1の既存xml/limits入力境界に含め、原典/実測を推測で埋めない。新しいPCML機能や新規scopeの追加ではない

## タスク点検ログ

- T1 R1 delegated: CHECK: ok / FINDINGS: 0。6b02366以降のtyped PCML/schema/借用metadata、共有XML owned容量と通常9/root oracle3/既存XML追加1を内部点検。一次資料/Source constructor/OS/Cargoはrootが担当
- T1 R2 delegated: CHECK: ok / FINDINGS: 0。R1以降のEMPTY規則とXMLのlexical flagを新規として点検。root Source constructor5caseと旧native exact1行動失敗を根拠にし、別parser/raw copyを作らない最小変更、sizeofによる先行課金、quoted > / comment / text/ref / child/BOM / 空pairの独立回帰を確認。root発見を独立指摘へ算入しない
- T1 root: 正確性（版/grammar/属性位置/全integer token/空sentinel/EMPTY）、規約（実ACS直読・複数Source観測・独自表現・単一消去owner/先課金・秘匿fmt）、要件（初期PCML範囲/未知の明示拒否/compile以降留保）、価値（T2が原文とmetadataを再複写せず解決できる）、リスク（parse admissionとlayout/値/host/通常peerを分ける・旧仮定の破棄）を確認。正式test/reviewと全task後crossの代替にはしない
