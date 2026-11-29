# タスク — 利用経路別の受入進捗

## 方針と依存
同一の台帳を検証・生成する不可分な変更を3コミットで進める。工数は得点に使わない。通常の製品ビルドは不要で、Pythonの入力境界と経路証拠を重点確認する。

## タスク
- [x] T1: 親14分類を固定してJSON台帳・重みの基準・初版スナップショットを作り、証拠と未受入条件を棚卸しする。
      対象: docs/migration/{progress.json,progress-basis-v1.json,snapshots/initial.json}、research A1
      依存: なし
      AC: AC1, AC2
- [x] T2: 再計算CLI、生成レポート、不正入力と版・細分化の回帰試験を実装する。
      対象: scripts/migration-progress.py、scripts/tests/test_migration_progress.py、docs/migration/progress.md、research A2
      依存: T1
      AC: AC2, AC3
- [x] T3: 更新規約、aidev運用、旧進捗の案内を同期する。
      対象: docs/migration/policy.md、README.md、AGENTS.md、親progress-inventory.mdとtasks.md、.aidev/config.yml、scripts/tests/test_migration_progress.py（更新時のfixture分離）、research A3
      依存: T2
      AC: AC4

## リスクと検証
証拠の本文が経路全体を裏付けるか独立点検する。重み合計、欠落分類、同版変更、細分化の保存、初版比較、失効と残件、生成差分をPythonで検証する。
