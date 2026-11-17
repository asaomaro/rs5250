# T6 coding検証記録

cell/NULL/raw ownerのpure検証と全database scalar/limits回帰。SQL wire/client/remote LOC/実ホスト/全workspaceの成功ではない。

- 最終Linux/Windows各 lib12＋limits9＋numeric10＋payload8＋temporal8＋values12＝59 passed/0 failed/0 ignored、6 binaries
- 同6成果物をNode/npm/npxの無いPATHで再実行し各OS59件成功。同caseの再実行を追加coverageへ合算しない
- 両OS client all-targets clippy -D warnings、compile-fail doc19（既存12＋raw/cell/container7）、Linux fmt --check成功
- Taskcheck T6 R1/R2とも0件。rootのcapacity/nested oracle追加はD19/D20へ分離。R2後のvalid nested assertionはR2確認済みとせず、正式60 reviewで独立確認する（上限2を守りR3を作らない）
- 初稿58件/同Node無し58でraw view inline・owned sparecapacity課金省略変異が生存した。独立サイズ期待値/予算不足oracleへ訂正し、追加nested基点変異も別receiptに残した。初稿を最終passへ合算しない
- 最終8変異（mapping→NULL、indicator0補完、view inline、sparecapacity、nested基点、frame/row cap混同、container domain/growth省略）は全てcompile成功後のruntime失敗。完全byte復元後に同59件を再成功
- 原典全signed16 getter/predicate Source pure2freshは親F44。native通常fixtureも全65,536signed×Known/Unsupportedをbounded groupで分類するが、実機で全indicatorが発行されたとの主張ではない
- 編集/format、独立点検、Linux/Windows Cargoと変異は直列またはsource固定。Source原典/実機とnative全体の統合は親testへ残す
