# 点検記録

## 上流独立点検
- requirements round1: CHECK ok / FINDINGS 0 [conv:-]
- design round1: [should] UTF16の出力予算とcodec byteが混在し拒否境界が曖昧 — 対応: D5でpointごとの置換有無検査に変更し、全encoded確保と単位混在を除去。元の根拠design上限表/欄の検証節 [conv:-]
- design round2: CHECK ok / FINDINGS 0。D5修正後の単位/責務を再点検 [conv:-]
- architecture round1: CHECK ok / FINDINGS 0。owner/view/borrow/予算/signatureの内部整合を独立点検 [conv:-]
- tasks round1: CHECK ok / FINDINGS 0。10task直列依存/AC/対象/T10 test責務を独立点検 [conv:-]

## タスク点検ログ
- T1 round1: [should] load/refの復元・返却field投影が元callのcatch内に入り採取器故障をoriginal errorへ保存できる — 対応: owned helperでOracleFailure化し、foreign field参照も拒否。load/ref/foreign/column故障を含む16条件と修正後採取SHA不変をroot確認 [conv:-]
- T1 round2: CHECK ok / FINDINGS 0。owned helperと失敗の伝播、foreign参照拒否、修正後SHA不変とscope/目標整合を独立再点検。上限2/2で完了 [conv:-]
