# 判断ログ: 20261211-native-resource-benchmark-linux

- **D1（非トートロジーなプロセスツリー残存検査と PSS 完全性）**: `ts5250-desktop` を `start_new_session=True` で起動し、計測中に観測した全 `(pid, starttime)` と `pgrp == root_pid` の双方で終了後残存 0 を検証した。また個別 PID の `Pss` が読取不可の場合は合計 `pss_kb` も `None` とし、無警告の部分合算を防いだ。
- **D2（T6 Linux 3 経路のみ加点・メモリ削減非ゲート）**: `AGENTS.md` に従いメモリ削減を採用ゲートとせず、全関連プロセス（3 本）の反復実測・回収確認・運用目標と制約の文書化（`docs/reference/native-resource-operations-linux.md`）および独立 `cross` 点検確定（`182ade7`）のうえで前回スナップショットを保存し、`T6.idle-linux`・`T6.active-linux`・`T6.long-run-linux` のみを受入済みへ更新した（67.9% → 71.5%）。Windows・GPU・実機長時間運転は未確認として明記した。
