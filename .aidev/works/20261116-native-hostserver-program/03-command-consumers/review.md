# レビュー記録

## tasks独立点検

- R1 delegated: CHECK: ok / FINDINGS: 0。tasks.mdだけを別contextで内部点検し、外部原典照合/上流実装照合は委譲していない
- root: 親T3/C6/C7/C9とのscope、8taskの対象/依存/AC、取得後typed failureと未通信Inputの区別、cacheとguard/予算/secret、両OS検証と親統合の分担を確認した。coverage --strictはfamily AC7/7、struct/cover gaps0。AC4/7を本子完了へ読み替えない

## タスク点検ログ

- T1 R1 delegated: CHECK: ok / FINDINGS: 0。bd796b0からのT1実装/依存差分と新規XML通常8・独立oracle4testだけを内部Rust点検した。原典/実機照合は委譲せずrootが担当
- T2 R1 delegated: CHECK: ok / FINDINGS: 0。5b0dabdからのtyped definition/borrow name validatorと通常9・独立oracle2testだけを内部Rust点検した。原典/実機のmetadata・selector表現の確定はrootが担当し、既存T1の再点検や外部照合は数えていない
- T3 R1 delegated: CHECK: ok / FINDINGS: 0。faf5cf2からのCL値/builder、metadata分類、共有decimal kernelとXML前後走査、通常14・独立oracle1testを内部点検。rootが原典/実機を所有し、外部照合を委譲していない
- T3 R2 delegated: CHECK: ok / FINDINGS: 0。rootの変異で未知keyword検査を外しても既存caseが必須不足で失敗する弱点を発見し、必須値＋未知keywordのcaseを追加した。R2はその追加だけを点検し、production sourceはR1後不変。最終14変異は全てbehavioral failureで検出し復元後成功。独立指摘件数へrootの検出を混ぜない
- T3 root: 正確性（単一count/emit、型とquote/qual/list）、規約（所有/原典/秘匿/予算）、要件（未知検証条件の明示拒否）、価値（実CDMLからの構築と未対応境界）、リスク（未接続のpure結果をnative実行へ広げない）を確認。parent/子の最終test/reviewやAC全体の合格は未判定
- T4 R1 delegated: CHECK: ok / FINDINGS: 0。c7dda5aからの二段階retrieval plan/両raw保持、Outputのstored prefix借用、通常8・root oracle2だけを内部点検。原典/実機/OS実行はrootが担当
- T4 R2 delegated: CHECK: ok / FINDINGS: 0。rootが見つけた収まるreceiver内の未返却CDMLをtyped成功にする境界について、full returned+8/availableの1規則と独立testを新規として点検した。旧実装でbehavioral red確認済み。rootの発見を独立指摘へ算入しない
- T4 root: 正確性（6引数/二往復/長さ域/UTF8/圧縮/原文借用）、規約（累積予算/消去所有/原典の事実/移行コード無し）、要件（raw保持とtyped失敗・自動第三要求無し）、価値（次の単一guard consumerへ渡せるplan）、リスク（T4 pure試験をnative実行やXMLgrammar/cache成功へ広げない）を確認。正式test/reviewは別途行う
