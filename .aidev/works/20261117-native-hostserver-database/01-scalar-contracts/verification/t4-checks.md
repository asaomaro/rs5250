# T4 coding検証記録

Text/Binary/Boolean/inline LOBのpure field codecと既存numericの対象回帰であり、SQL consumer/remote LOC/stream/実ホスト・全workspaceの成功ではない。

- Linux/Windows各 lib12＋database_numeric10＋database_payloads8＝30 passed/0 failed/0 ignored、3 binaries
- 同3成果物をNode/npm/npxの無いPATHで再実行し、各OS30件成功。同じcaseを追加coverageへ合算しない
- 両OS client all-targets clippy -D warnings、compile-fail doc6、Linux fmt --checkが成功
- 独立taskcheck T4 R1は0件。root原典確認とSource pure2freshは親F41/receiptへ別記録し、native実機成功に読み替えない
- 6意味変異（graphic prefixをbyte数化、variable tail誤読、純DBCS固定pad変更、不正Boolean補完、text emit work省略、text spare capacity無視）はすべてcompile成功後のruntime失敗。完全byte復元後に同30件を再成功
- source編集/変異/Linux Cargo/Windows Cargoは直列。Boolean raw欠落の例外、CCSID/graphic制約、固定padding保持とfield内tail初期化はD10を参照
