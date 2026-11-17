# T5 coding検証記録

ISO日時fieldのpure型・変換と既存numeric/payload回帰の対象検証であり、native SQL/stream/remote LOC/全package/workspace成功ではない。

- 最終Linux/Windows各 lib12＋numeric10＋payload8＋temporal8＝38 passed/0 failed/0 ignored、4 binaries
- 同4成果物をNode/npm/npxの無いPATHで再実行し、各OS38件成功。同じcaseを追加coverageに合算しない
- 両OS client all-targets clippy -D warnings、compile-fail doc12（既存6＋日時owner6）、Linux fmt --checkが成功
- Taskcheck R1はnit1（planのsecret ASCIIについてコメント不一致）を最小修正、全T5 R2は0件。rootの一次F42/F43と変異oracle gapは独立に記録した
- 初稿Linux37件は成功したが、9桁以降0補完変異が生存。初稿receiptを別保存し、非0の10..12桁目を持つ二つのwire oracleを追加した。初稿を最終passへ合算しない
- 最終runtime変異7件（century閏則、hour24正規化、9桁以降0補完、hour24非0fraction受理、sparecapacity、emit work、精度0幅）は全検出。source完全byte復元後、同38件を再成功
- 編集/format、独立点検、Linux/Windows Cargo、変異はsource固定または直列。Source pure2freshと実機2freshのscope、弱い初稿fixtureは親F42/F43/receiptを参照
- NULL/MappingError/Unsupported/row metadata parserとwire/client/GUIは未完了。子T5だけの合格とする
