# Review: 20261213-native-dtaq-live

## 1. 初回独立最終レビュー（`62a8f070-a534-4360-98de-86a6bef8b9d0`）
- 判定: `CHANGES_REQUESTED`
- MUST 1 件: `scripts/hostserver-dtaq-live.py` (`decode`) の厳格 JSON デコード（`common.decode_document`）・整数型 `version == 1`・閉じた失敗分類 `STEP_FAILURES`・`ok == False` 時のステップ数/ステップ名整合検査。
- SHOULD 1 件: `test-result.md` の AC1〜AC4 番号対応ずれ。
- NIT 2 件: `hostserver_dtaq_live_probe.rs` の `admit(&input)` 直後 `drop(input)`、`design.md` の `--self-check` 例へ `"steps":10` 追記。

## 2. 修正後再レビュー（`62a8f070-a534-4360-98de-86a6bef8b9d0`）
- 判定: **`APPROVED`**
- MUST: 0 件 / SHOULD: 0 件 / NIT: 0 件
- 確認事項:
  - `scripts/hostserver-dtaq-live.py` の `common.decode_document(raw)`・閉じた `STEP_FAILURES`（全 10 工程・20 失敗コード 1 対 1 一致）・負対照 5 件拒否を確認。
  - Linux / Windows 双方での再ビルド・PUB400 2/2 合格・秘密非漏洩・ユーザー所有ファイル非改変を確認。
