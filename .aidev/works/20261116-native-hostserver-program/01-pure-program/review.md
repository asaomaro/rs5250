# レビュー記録

## タスク点検ログ

- T1 R1: CHECK ok / FINDINGS 0（delegated）。対象はstrict API/private codec helper/strictとallocation試験。一次Source照合はrootの別観測、既存Codec補正T6は未実装の次taskとして区別。指摘0を正式review合格へ読み替えない。

- T6 R1 [must]: 共有Euro補正が端末表示にも波及する境界の記録が不足し既存回帰が失敗した。D5と公開表示契約に情報保持の例外を記し、元HOD観測を保持したまま930/939 E1の2例を明示assertへ同期した — 根拠: codec.rs::sbcs_scalar、text.rs::byte_text、text_tests.rs::all_full_unicode_bytes_match_current_scalar_rules [conv:-]

- T6 R2: CHECK ok / FINDINGS 0（delegated）。意図した表示差と元の観測を同時assertする修正を含むT6差分を再点検した

- T2 R1/R2: 各CHECK ok / FINDINGS 0（delegated）。pure値/名前/能力/引数/予算と文書のT2差分を点検した。R2はclippy由来の等価な構文修正後。rootのcompiler/lint診断を独立点検の件数へ含めない

- T3 R1: CHECK ok / FINDINGS 0（delegated）。pure RLE/予算/atomic count→emit、内部数値oracleと文書のT3差分を点検した

- T4 R1: CHECK ok / FINDINGS 0（delegated）。pure要求のpreflight/予算/secret所有、Source内部数値oracle、0allocation bindとtest専用allocator、文書のT4差分を点検した

- T5 R1/R2: 各CHECK ok / FINDINGS 0（delegated）。raw所有/range/予算/unknown/属性警告と原典事実の文書同期を点検。R2はroot compiler/lint修正後のordinal/mapping両passも確認した。compiler/lint指摘をtaskcheck件数に混ぜない
