# レビュー記録

## タスク点検ログ

- T1 R1: CHECK ok / FINDINGS 0（delegated）。対象はstrict API/private codec helper/strictとallocation試験。一次Source照合はrootの別観測、既存Codec補正T6は未実装の次taskとして区別。指摘0を正式review合格へ読み替えない。

- T6 R1 [must]: 共有Euro補正が端末表示にも波及する境界の記録が不足し既存回帰が失敗した。D5と公開表示契約に情報保持の例外を記し、元HOD観測を保持したまま930/939 E1の2例を明示assertへ同期した — 根拠: codec.rs::sbcs_scalar、text.rs::byte_text、text_tests.rs::all_full_unicode_bytes_match_current_scalar_rules [conv:-]

- T6 R2: CHECK ok / FINDINGS 0（delegated）。意図した表示差と元の観測を同時assertする修正を含むT6差分を再点検した

- T2 R1/R2: 各CHECK ok / FINDINGS 0（delegated）。pure値/名前/能力/引数/予算と文書のT2差分を点検した。R2はclippy由来の等価な構文修正後。rootのcompiler/lint診断を独立点検の件数へ含めない

- T3 R1: CHECK ok / FINDINGS 0（delegated）。pure RLE/予算/atomic count→emit、内部数値oracleと文書のT3差分を点検した

- T4 R1: CHECK ok / FINDINGS 0（delegated）。pure要求のpreflight/予算/secret所有、Source内部数値oracle、0allocation bindとtest専用allocator、文書のT4差分を点検した

- T5 R1/R2: 各CHECK ok / FINDINGS 0（delegated）。raw所有/range/予算/unknown/属性警告と原典事実の文書同期を点検。R2はroot compiler/lint修正後のordinal/mapping両passも確認した。compiler/lint指摘をtaskcheck件数に混ぜない

## 正式レビュー R1

- 対象: `48e960f..a2eb00b`、親tasks T1のpure slice全6task。parentの未実装consumerを完了とみなさず、test-resultのslice判定を使用した
- 要件適合: coverage ac7/design7/tasks7、struct/cover gap0、no_ac0。子のAC1/3/6の割当てが実装/文書/試験に対応する。親AC2/4/5とAC7の結合/実機は未完了のまま次子/親へ残した
- 価値適合: strict/値/RLE/完成要求/raw返信が同じownerと新native表現を用い、後続consumerがwireや値を作り直さず使える。Node API互換/移行や独立socketを追加せず、raw keeperによりtyped失敗で業務callを再送しない経路を作った
- 正確性: rootがSource/実機の事実を確認し、別contextの正式R1も全6taskの所有/入出力/予算/unknown/metadataを内部点検してCHECK ok/FINDINGS0。個別変異/OS行列とcross0を併用した。Source原典照合そのものは委譲しない
- 規約適合: pure/client依存分離、直接owner依存、非Clone/非Serialize/Debug秘匿、stderr/stdoutを汚さない純粋処理、原典事実からの独立実装、実識別子非追跡、task単位commitを確認した
- 保守性: Codec mappingを単一ownerへ寄せ、countとemitを共有、native予算とHostCapabilitiesを分離、ReplyPlan/原本/型値の責務を分けた。既存loggerやtransportを複製せず、役割の異なる保存用textとstrict/表示helperを混同しない
- 実施方法: 利用可能toolに組込みcode-reviewコマンドは無く、rootの5観点点検と独立contextの内部レビューを併用した。初期codingのtaskcheck指摘1件を正式レビュー件数へ再掲しない
- 判定: must0 / should0 / nit0。review通過は子sliceだけであり全parent AC/移行完了ではない
- レビュー補助: 複数ownerに跨がる大きな差分のためwalkthrough.mdを作成する
