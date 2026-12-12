# レビュー

## タスク点検ログ
- cross round1: CHECK ok（nit 1: `scripts/native-resource-benchmark-linux.py` の `max(... pss_kb ...)` へ `default=None` を追記済み）。T6 Linux 3 経路の反復計測・`/proc` 集計と非トートロジー残存検査・文書数値一致・Node 無し PATH と未確認範囲明記を確認 [conv:-]

## 独立最終レビュー
- round1: VERDICT approve / MUST 0 / SHOULD 0 / NIT 1
  - [nit] `scripts/native-resource-benchmark-linux.py:433-439` の `exercise_5250` ポーリング内で 1 反復に最大 4 回 `GET` している（計測結果・受入条件への影響なし、差し戻し対象外） [conv:-]
