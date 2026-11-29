# レビュー

## タスク点検ログ

- T1 round1 must: HPT取得のUI結合証拠が不足。手動帳票の元1/14をSCS/HPT・各OSの1/56へ保存配分し、HPTは未検証に訂正。
- T1 round1 should: 未受入のOS依存経路をLinux/Windowsへ対称分割。各目的の合計1/14は維持。
- T1 round2: CHECK ok / FINDINGS 0。133経路、14分類、分類内の重み保存と証拠境界を再点検。
- T2 round1: CHECK ok / FINDINGS 0。計算、証拠役割、指紋、比較と保存則、CLIの12負例・回帰試験を独立確認。
- T3 round1 should [conv:-]: 最新台帳へ初版固定値をassertしており正当な次回更新で試験が失敗する。初版fixtureをsnapshotへ分離し、最新CLIの期待重みはFractionから計算するよう修正。
- T3 round2: CHECK ok / FINDINGS 0。初版fixture分離・最新CLI動的比較と更新規約の整合を再点検。
- cross round1 should [conv:-]: 親台帳から新レポートへの相対リンクが1階層多かった。両ファイルを../../../docs/migration/progress.mdへ訂正。
- cross round2: CHECK ok / FINDINGS 0。親台帳2リンクの実在解決を確認。

## 正式レビュー round1

- 独立レビュー: CHECK ok / FINDINGS 0（must 0 / should 0 / nit 0）
- 要件・価値: AC1〜AC4は全て被覆。経路の完了を実装・結合・独立点検の証拠で判定し、工数や件数は加点しない
- 正確性: 14分類各1、origin保存、66.7％・完全受入50.0％、同版差0、新完了なし、版跨の比較不能を確認
- 規約・保守: CLIを計算の所有元とし、更新規約とREADME・親台帳・aidev smokeを同期。12試験と生成一致を独立再実行
- 既知の限界: 証拠内容の意味的な適合は人と独立レビューが担う。CLIはファイル存在だけで受入内容を保証しない。未確認62経路は残りとして維持
