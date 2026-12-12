# Tasks — `20261212-native-resource-benchmark-windows`

- [x] T1: Python 標準ライブラリ + Win32 `ctypes` のみを用いる `scripts/native-resource-benchmark-windows.py` を実装し、native Windows Python (`py -3 -I`) で `idle`（3 ラウンド）・`active`（2 ラウンド）・`long-run`（2 ラウンド×5 サイクル×4 系統）を実行する
      AC: AC1, AC2, AC3, AC4
- [x] T2: 実測結果・運用目標・制約を `docs/reference/native-resource-operations-windows.md` および `task-results.md` / `test-result.md` へ記録し、独立最終レビュー承認後に台帳（`T6.idle-windows`, `T6.active-windows`, `T6.long-run-windows`）を更新する
      AC: AC5
