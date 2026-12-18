# 判断記録: 20261218-native-tn5250-pub400-live

- **D1（2026-12-18）**: 利用者指示「実IBMiは、pub400を使ってください」に基づき、既存の `crates/server/examples/display_session_probe.rs` と `scripts/tn5250-session-live.py` へ `enhanced_live` / `printer_live` シナリオを統合する。既存の 3 シナリオの JSON スキーマと単体試験は変更せず後方互換を保つ。
- **D2（2026-12-18）**: PUB400 での実測は読み取り専用かつ認証ユーザー自身のジョブ範囲（`DSPJOB` + `F4`/`F1`/`F12`/`F3`、`DSPJOB OUTPUT(*PRINT)`、`SIGNOFF`）に限定し、他者資産変更・永続オブジェクト作成・スプール削除は行わない。
- **D3（2026-12-18）**: PUB400 のホスト側ポリシー（仮想プリンター自動生成可否や印刷ライター稼働状態等）により一部経路が成立しない場合は、合成結果で補完せず実測された固定エラー分類と制約をそのまま記録し、`progress.json` の受入判定を過大主張しない。
