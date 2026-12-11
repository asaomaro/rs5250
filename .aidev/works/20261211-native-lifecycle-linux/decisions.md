# 判断ログ: 20261211-native-lifecycle-linux

- **D1（`settings.lock` 排他所有に基づく二重起動契約）**: `crates/server/src/settings/disk.rs:72-91` が同一 `--state-dir` に対して OS ファイルロック（`TryLockError::WouldBlock` → `StorageBusy`）を取る設計を確認したため、二重起動では 2 台目がサーバーを起動せず `status-visible` で安全終了し、1 台目の待受けと接続中端末へ干渉しないことを検証契約とした。
- **D2（製品コード無改変・`T5.lifecycle-linux` のみ加点）**: 実端末接続中 `SIGTERM`・二重起動排他・クラッシュ直前新規保存＋`SIGKILL`＋再起動復元と 5250 AID・異常起動回収がいずれも現行製品コードで成立したため製品変更を行わず、`docs/migration/policy.md` に従い `cross` 点検確定（`d4620f1`）後に前回スナップショットを保存して `T5.lifecycle-linux`（重み 1/15）のみ受入済みへ更新した（66.9% → 67.3%）。
