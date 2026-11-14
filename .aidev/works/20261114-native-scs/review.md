# レビュー記録

## タスク点検ログ
- [should] T1 round1: observeが戻り値のtag変換失敗まで原版例外として捕捉していた。callだけをtryしtaggedを捕捉外へ移した。Map戻りの採取器失敗と原版Errorを別に確認し、旧版へ戻す変異を検出・復旧。修正後の新規a/bはfixture全byteと同一。round2は0件 — 根拠: reference/scs-oracle/values.mjs::observe [conv:-]
- T1検証: decoder1653/report729/HTML50/primitives32、108指紋。作者の2snapshot/RLE完全等価/CLI7拒否/既存先不変/canary/計算中throw未出力に成功。rootも別a/b再採取・全指紋・全tag/bits/unit/object順序/RLE28箇所のlengthを検査。必須alt未指定をJS-onlyへ修正後に再採取した。4,265,296bytes、sha256 90a811b5589cebf58cac760172843b0d39c58afcefccb74100463059687ea8fe。rootのnative目標は37case236checksで別保存し、1399の未定義pairも別に確認。ACS/実機/両nativeの証拠を保存。未計画探索0
