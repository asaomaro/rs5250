# T3 coding検証記録

最終のsigned16 metadata版だけを合格対象とする。数値adapterのpure検証であり、SQL socket/consumer実機成功・全workspace・子正式test完了ではない。

- Linux/Windows各: lib11＋database_numeric10＝21 passed/0 failed/0 ignored、2 binaries
- 同2成果物をNode/npm/npxが無いPATHで再実行し、各OS21件成功。同じcaseであり追加coverageへ合算しない
- 両OS client all-targets clippy -D warnings、compile-fail doc6件（既存4を含む）、Linux fmt --checkが成功
- Taskcheck R1/R2は各0件。両者の間にrootが原典signed getterを確認しu16初稿を訂正した。一次照合は委譲せず、root指摘をdelegated件数に混ぜない
- 最終変異6件（整数scale欠落、NaN payload正規化、emit前work欠落、decimal spare capacity未課金、負scaleを0へ補完、float precision0固定）はruntime失敗で検出し、完全byte復元後に同21件を再成功
- 訂正前の両OS20件/旧変異5件は別receiptへ残し、現在の合格に使わない。Type signed化は実機7positive shapeの保持を変えない
- 親research F39のSource定数7CAST prepare-only2freshとF40のSource3format getter/synthetic負scale2freshを原典の別経路証拠とする。実ホストの負metadataやnative SQL成功とは主張しない
- 文字/NULL/日時/remote LOCは後続task/子へ残し、数値ValueDescriptorとSqlValueだけを確定する。raw bytesは元ownerの保持、typed backing/inline storageは別lease、所有/全copy消去の限界は維持する
