# Review — `20261212-native-lifecycle-windows`

- 独立最終レビュー担当: `research` サブエージェント (`49726f85-b915-4dbc-9dd6-6922fece7936`)
- 判定: **APPROVED**（`MUST: 0 / SHOULD: 0 / NIT: 1`）
- 対象 HEAD（分岐元）: `1258606`

## 確認結果
1. **AC1〜AC5・native Windows 証跡**: `scripts/native-lifecycle-windows.py`（Python 3 標準ライブラリのみ・既定 `--web-root ui/dist`・Node なし PATH）で、5250 接続中通常終了（`CTRL_BREAK_EVENT`→0・待受け閉鎖・ホスト閉鎖）、二重起動 `settings.lock` 排他と 1 台目継続、クラッシュ直前保存＋`TerminateProcess` 強制終了後の設定復元と `secondary` 5250 `commit_draft`（`AB`/`XY` + Enter `0xF1`）往復、および `early-exit`/`missing-assets` の全 4 フェーズが 2 ラウンド連続で通過したことを確認。
2. **安全性・境界**: 秘密・実機本文・固有ユーザー名パスなし。OS 再起動/電源断障害および実機 IBM i 接続との境界が明記されている。
3. **非ブロッキング指摘（NIT 1 件）**: `run_5250_peer` の `ConnectionResetError` 許容をクラッシュフェーズ限定フラグにするとより厳格（動作影響なし）。
4. **台帳更新承認**: `T5.lifecycle-windows` の受入済み更新を承認。
