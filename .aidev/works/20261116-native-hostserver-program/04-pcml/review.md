# レビュー記録

## tasks独立点検

- R1 delegated: CHECK: ok / FINDINGS: 0。tasks.mdだけの内部一貫性を別contextで点検し、上流元文書/リポジトリ実装/一次照合を委譲していない
- root: 親T4/C8/C9のscopeと7taskの対象・依存・AC、grammar/compile/input/返却の検査時点、offsetfrom ancestorとint値ref、raw/typed atomic結果、能力/予算/guard/取消、通常peerと親liveの分担を照合した。coverage --strictはfamily AC7/7、struct/cover gaps0。AC7の親統合/子05を本子完了へ読み替えない
- root: D3のowned XML保持容量はT1の既存xml/limits入力境界に含め、原典/実測を推測で埋めない。新しいPCML機能や新規scopeの追加ではない

## タスク点検ログ

- T1 R1 delegated: CHECK: ok / FINDINGS: 0。6b02366以降のtyped PCML/schema/借用metadata、共有XML owned容量と通常9/root oracle3/既存XML追加1を内部点検。一次資料/Source constructor/OS/Cargoはrootが担当
- T1 R2 delegated: CHECK: ok / FINDINGS: 0。R1以降のEMPTY規則とXMLのlexical flagを新規として点検。root Source constructor5caseと旧native exact1行動失敗を根拠にし、別parser/raw copyを作らない最小変更、sizeofによる先行課金、quoted > / comment / text/ref / child/BOM / 空pairの独立回帰を確認。root発見を独立指摘へ算入しない
- T1 root: 正確性（版/grammar/属性位置/全integer token/空sentinel/EMPTY）、規約（実ACS直読・複数Source観測・独自表現・単一消去owner/先課金・秘匿fmt）、要件（初期PCML範囲/未知の明示拒否/compile以降留保）、価値（T2が原文とmetadataを再複写せず解決できる）、リスク（parse admissionとlayout/値/host/通常peerを分ける・旧仮定の破棄）を確認。正式test/reviewと全task後crossの代替にはしない
- T2 R1 delegated: [must] 参照先intの祖先array文脈依存が辺/依存順/循環検査から漏れる — 根拠: compile::topological、子D10/D12 [conv:-]。findings1を修正前にCLI report済み。ArrayContext辺を予算/依存順/循環検査へ加え、子又は孫の位置に依存するcountを拒否。有効な外側scalar→array→要素の順序と独立回帰を重点31で確認。意味ある変異/復元の証跡はT2検証表へ同期する
- T2 R2 delegated: CHECK: ok / FINDINGS: 0。ArrayContext修正に加え、D13の単一numeric plan、元宣言とclone全subtreeの登録順、既展開children snapshot、source/instance別identity、linked children、新capacity全量の先行課金を新規の規則として点検。一次資料・Source・OS・Cargoはroot所有のまま。R2後のClippy question_mark指摘1は同値なOptionの早期return表現へ最小補正し、行動変更へ拡大しない
- T2 root: 正確性（global structと外側numeric scopeの分離・展開可視性・匿名・明示/暗黙の循環・型幅/precision・literal0次元・usage未指定・VRM・subset/repeat order・QSYS purpose）、規約（原典直読/複数観測/旧断定の撤回・独自表現・single raw owner・消去target/借用view・予約前予算・非露出fmt）、要件（新native compiled handle・対応範囲/未知の拒否・旧互換なし）、価値（後段が文字列探索/型幅/precisionを再実装せず使える）、リスク（compileの合格を値/layout/通信へ広げず、動的index不足と未指定usageはprepareで拒否）を確認。正式test/reviewと全task後crossの代替ではない
- T3 R1 delegated: CHECK: ok / FINDINGS: 0。3dea258以降のflat値owner/affinity/shape/capacity/ScalarCodec/exact init/float核/明示trimを内部点検。Sourceの字句/数値/例外判断の一次照合とOS/Cargoはroot所有。rootのexponent結果scaleとstruct init補正は別の行動反証として記録し、独立指摘へ加算しない
- T3 R2 delegated: CHECK: ok / FINDINGS: 0。D21のsafe compaction/erasure核とinitialized bufferの直接検査、空だが大spareなVec/metadata Total0の独立予算assert、floatのsingle-round境界を新規として点検。forbidunsafeを緩める観測案は全て撤去し、compiler拒否を行動成功/反証へ数えない。R2後のfloat finite carryはSource追加4caseに基づくtest内assert補強だけで、production演算は変更しない
- T3 root: 正確性（scalar/struct/array payload・同owner/program/親子・重複/余分/Absent・静的count・全保持capacity/新node/depth/metadata・exact整数/decimal/byte・float直接IEEE・char byte幅/明示UTF16 trim/旧tail消去）、規約（原典/2fresh/合成数値/独自表現・Node/Java依存なし・型付き消去owner/固定fmt・unsafe禁止維持）、要件（既存ValueType/Decimal/strict codec再利用・旧JS/Java object wrapperなし）、価値（T4へ新native入力を渡しCCSID/shape/能力検査を共有）、リスク（required/VRM/動的寸法・layout・返却tree・client/実機は未完了）を照合。29変異の全exact1行動失敗と復元後両OS重点48で反証し、正式test/reviewや全task後crossへ置き換えない
- T4独立点検R1/R2（各0件）: R1は初回prepare、R2はfresh operationへのretained input再admissionを新規規則として点検した。rootのreadmission独立oracleは補正前exact1testで行動失敗したため、R1の0を正しさの代用にしていない。正式60 reviewはT7後に別実施する
- T4 root5観点: (1) 要件適合はpure prepare/予算/秘匿のAC1/3/4/6の範囲、実接続AC2/T5typed返却/T6guardを代弁しない。(2) 価値はnative入力を一要求へ落とす境界であり旧NodeのAPI/移行値/互換wrapperを持たない。(3) 正確性はSource25条件/2freshと独立wire oracle、23退行反証、readmissionの実redで点検した。(4) 規約は原典をroot直読、secret owner/固定fmt/純粋feature/累積予算、vendorと実機識別子の非追跡を確認した。(5) 検証品質は構造不一致テストにfallback initを加えてmissing値拒否との混同を除き、caller overrideはdynamic widthでも検査を迂回しない条件を補強した。変異はcompiler拒否を成功へ数えず全原文を復元した
- T5独立点検R1/R2（各0件）: R1はatomic返却/layout/shared NumericSourceを、R2はD37のCallReply/AttributesReplyのraw.capacity admissionとD34のBudget前提を含めて点検した。rootはR2が両関数の実物を読んだ結果であることを確認した。正式60 review/crossはT7後に別実施する
- T5 root5観点: (1) 要件適合はpure typed返却/秘匿/予算/Source観測のAC1/3/4/6の範囲で、T6の通信/絶対期限/取消や実機を代弁しない。(2) 価値はnative immutable値snapshotとrawを別に保つことで、Sourceが捨てるknown input/lazy getter依存をD36の実測例外として持ち込まず、旧Java/Nodeのmutable object互換層を作らない。(3) 正確性はSource30条件/2fresh、逐次overlay/offset/ordinal/actual範囲と37種の退行反証で点検した。(4) 規約はroot原典直読・scratch限定・固定fmt/消去owner・純粋feature・paired raw admission・単一累積Budgetを確認した。(5) 検証品質はper-element offsetに異なる1/4を与え、same-count snapshot保持と新count境界を対にし、raw capacityの独立2redと既存2fixtureのowner差補正を分けた。Windows混在runは最終行列に数えない

- T6独立点検R1/R2（各0件）: HEAD1420e48以降のexecute_pcml・export/Phase/probe対同期とprivate/公開/独立peer試験を別コンテキストで実読。R1の最終固定形式は再送で確認し、R2は別reviewerが累積Budget/入力owner/guard/cacheの既存ownerも点検した。rootは両OS検証と10種exact1行動反証/復元を所有し、原典照合を委譲しない
- T6 root5観点: 要件はAC1〜6のうちPCML接続consumerの範囲、価値はnative値から同じ認証済み会話への一要求、正確性は型拒否と会話失敗/RC/disposition/再利用/絶対期限/取消、規約は消去owner/固定fmt/先行予算/Node非依存、検証品質は同じsocket counterとEOF/生raw/実allocation消去を別々に確認した。通常実行/compiled replay/変異は重複するため足し合わせず、実機/GUI/実send-stallへ広げない

- T7 R1 delegated: [should] smokeのpcml_nativeに事前build案内を追加する — 根拠: .aidev/config.yml:4、AGENTS.mdの起動確認手順 [conv:-]。findings1を修正前にCLI reportし、AGENTS/専用referenceへ明示buildを追加。R2はCHECK ok/FINDINGS0で解消を確認
- T7 root5観点: 要件はPCMLの公開契約/例/対応限界、価値は新native Rust利用者が旧JSを介さず入力からprepare/同接続APIへ到達できること、正確性は実API照合と両feature mainの完全JSON検査、規約はNode不要/架空値/秘密非露出/原典の独自表現、保守性は専用referenceへ集約し既存2文書をlink同期することを点検した。formal cross/test/reviewは別ゲートのまま保持する
