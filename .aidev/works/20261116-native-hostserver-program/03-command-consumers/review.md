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
- [must][conv:-] T5 R1 delegated: client/command/definition.rsのfinish_definedが元ClArgumentをCL返信待機まで保持していた。parent architecture「一回の通信要求」の元入力所有drop契約に反する / 対応: frame準備直後にdrop(arguments)。peerが返信を保留中、実deallocation直前の消去を観測するroot回帰を追加し旧版red→修正版greenを確認した
- T5 R2 delegated: CHECK: ok / FINDINGS: 0。元入力dropと保持中future/実peerによるerasure回帰、同箇所のif-let chain整形だけを再点検。R1のmustは修正済み、正式reviewの指摘件数へ混ぜない

- T5 root: 正確性（同じguard/期限/予算、rawとtyped、最後の要求delivery）、規約（元入力消去/原典の事実/先課金/秘密非露出）、要件（取得/構築/再利用と失敗分類）、価値（後続consumerが使える接続入口）、リスク（cached-onlyとremote受信、Sourceとnative実機、Arc/OSの保証限界）を確認。正式reviewへT5の指摘1件を再計上しない

- T6 R1 delegated: CHECK: ok / FINDINGS: 0。acdaa3bからのpure queue/共通range copy/通常11・root oracle3だけを内部点検。原典/own QTEMP実測・OS/Cargoはrootが担当
- T6 R2 delegated: CHECK: ok / FINDINGS: 0。root mutationで見つけたtest条件の交絡を除くopaque keyと独立count/region/empty fixtureの追加だけを点検、productionはR1後不変。最終21変異はbehavioral failureで検出し復元後成功 [conv:verify-by-mutation]
- T6 root: 正確性（固定176/非整列field/各part/empty/API拒否/partial/key/zero）、規約（原典の事実・消去所有・先課金・range copy共有）、要件（1request plan・raw保持・再取得無し）、価値（同じprogram guardへ渡せるqueue入口）、リスク（Source実機とpure/nativeの範囲・未返却availableを合成しない）を確認。正式reviewの代替とはしない

- T7 R1 delegated: CHECK: ok / FINDINGS: 0。ef0c340からのqueue client/共有finish_typed核/phase・formatter・peer7/private2だけを内部点検。rootが一次/OS/Cargo/変異を担当
- T7 root: 正確性（全action一要求・同counter・部分frame・raw/typed/API/empty・Closed）、規約（共通guard/cache核・消去所有・累積予算・出所）、要件（Foreverでも同期限・取消後再送無し）、価値（定義と同一接続のqueue入口）、リスク（peerと実機を分け、PossiblySentからremote取消を推測しない）を確認。正式reviewの代替とはしない

- T8 R1 delegated: CHECK: ok / FINDINGS: 0。641be8b以降の現行API reference2本・境界対応表・cached target早期dropとheldfuture/peer消去回帰1を内部点検。rootの旧製品red→修正版greenを独立指摘件数へ混ぜない
- T8 root: 正確性（hitで不要な元targetを解放・snapshot維持・同counter）、規約（実解放前消去観測・既存allocator再利用・固定error・移行コード無し）、要件（公開API/保証限界とcross対応表）、価値（後続PCML/呼出側の実入口）、リスク（Source/pure/peer/native実機の範囲と旧前提の撤回）を確認。全行列と文書例の結果はT8 receiptへ記録し、正式reviewは別に行う

## coding横断点検

- cross R1 delegated: CHECK: ok / FINDINGS: 0。T1..T8全体のXML→定義→CL→二段取得→client/cache、queue→共通guard/完了核、累積Budget・消去所有・raw/typed/Delivery/dispositionの交差だけを内部点検した。単一taskの指摘を再掲せず、T5の修正済み1件やroot T8の発見を新規指摘へ算入しない
- root: verification/t8-boundaries.mdの各owner/既存回帰、D34の保持中futureによる元target消去、全business factory無効化、各consumerの後置deadline、二往復のlast deliveryを照合。PCML/新probe/親実機/GUI結線を完了へ昇格させていない

## 正式レビュー R1

- 要件適合（root）: coverage --strictのfamily AC7/7、struct/cover gaps0を確認。本子AC1/2/3/5/6のpure/peer範囲と、PCML/親実機/最終handoffの未完了をtest-resultと照合。親ACを完了へしない
- 価値適合（root）: 後続が認証/socket/値変換を複製せずnative定義/CL/queueを利用できる入口で、旧Node/JS/設定互換を足していない。再送しない副作用契約とraw保持がUS1/3へ繋がる
- 正確性・保守性: 独立内部reviewを併用し1件。rootも実物ClValue/Decimal/SecretBytesの所有とlen/capacityの差を確認した
- 規約適合（root）: 原典/実機の事実優先、情報を失わないraw、同Budget/guard/期限/消去owner、独自表現と通常試験の独立を確認。rootは実ACS MessageQueue.receive/Command.refreshXML/ErrorCodeParameterを開き直して固定format/順序/二段取得/error初期値を照合した。vendor表現は持ち帰らない
- [should] ClValue::decimalのTotalBytes課金が保持容量を過少計上する。Decimal::newはVec capacityを維持し、capacity1MiB/len1のdigitsをTotalBytes=1で受理できる。String/groupと同様に移譲された実容量を課金する — 根拠: crates/hostserver/src/program/cl.rs:60、values.rs:55、docs/reference/native-program-values.mdのTotalBytes契約 [conv:-]
- taskcheckで修正済みのT5/T8の元入力寿命は再発なし。should1を修正するためcodingへ差し戻す。旧タスク指摘を正式reviewへ再計上しない

## 差し戻し修正のタスク点検

- T9 R1 delegated: CHECK: ok / FINDINGS: 0。R1should1に対するsecret ownerのcrate-private capacity→Decimal→ClValue課金の最小差分と独立境界回帰だけを点検した。正式review R1のshould1をtaskcheck新規指摘へ再計上しない
- T9 root: 正確性（元Vec capacity/論理桁数を分ける・exact/直前境界）、規約（単一owner/数値だけのcrate-private参照・原文の消去・先課金）、要件（保持予算と変換値の独立）、価値（ClValue受入れで保持量が偽られない）、リスク（allocatorの実ページ/overhead測定を主張しない・公開API不変）を確認。正式review R2は後続で解消と差分へ絞る

## coding再開後の横断点検

- cross R2 delegated: CHECK: ok / FINDINGS: 0。R1以降のT9修正に関連する移譲ownerの保持capacityとClValue各constructor/共通Budgetの交差不変条件に絞って確認した。元Vecを複写/縮小せず一つのownerから容量を参照する。旧指摘や無関係な既存欠陥を再掲しない

## 正式レビュー R2

- 範囲: R1should1の解消とT9の差分に限定。正確性/保守性の独立内部併用はCHECK: ok / FINDINGS: 0。元Vecを縮小/複写せずSecretBytes→Decimalからcapacityを参照し、同じClValue保持予算へ課金する最小変更を確認した
- root要件/価値/規約: coverage --strictのfamily AC7/7、struct/cover gaps0、全9taskのAC付与を再確認。公開値/精度/scale/API不変、先行課金と消去owner、独立容量境界の旧source red→green、両OS/Node無し/文書例、source一致を照合。未確認のPCML/親統合/実機を成功へしない
- R1should1は解消済み。R2新規must/should/nitは0/0/0、通算must0/should1/nit0、未解決0。旧taskcheck指摘や無関係な旧欠陥を再掲しない
- 差分が大きく、XML/値/会話所有が複数moduleを跨ぐためwalkthrough.mdを作成した。vendorコード/実データを再掲せず、読むowner/制御フロー/検証限界をまとめる
