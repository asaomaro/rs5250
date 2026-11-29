# レビュー

## タスク点検ログ

- T1 round1 must: HPT取得のUI結合証拠が不足。手動帳票の元1/14をSCS/HPT・各OSの1/56へ保存配分し、HPTは未検証に訂正。
- T1 round1 should: 未受入のOS依存経路をLinux/Windowsへ対称分割。各目的の合計1/14は維持。
- T1 round2: CHECK ok / FINDINGS 0。133経路、14分類、分類内の重み保存と証拠境界を再点検。
- T2 round1: CHECK ok / FINDINGS 0。計算、証拠役割、指紋、比較と保存則、CLIの12負例・回帰試験を独立確認。
- T3 round1 should [conv:-]: 最新台帳へ初版固定値をassertしており正当な次回更新で試験が失敗する。初版fixtureをsnapshotへ分離し、最新CLIの期待重みはFractionから計算するよう修正。
- T3 round2: CHECK ok / FINDINGS 0。初版fixture分離・最新CLI動的比較と更新規約の整合を再点検。
