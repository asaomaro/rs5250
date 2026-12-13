# Tasks: 実機 IBM i (PUB400) 型付き CL 業務操作検証

- [x] T1: 既存 `hostserver_program_probe` と `scripts/hostserver-program-live.py --scenario queue` を Linux x86_64 および Windows 11 x86_64 双方でビルド・`--self-check`・PUB400 実機連続 2 ラウンド検証・`aidev smoke` を完了する（実機不具合が出た場合は最小修正して再検証する）
      対象: 検証実行および結果記録（不具合修正時のみ対象 crate/example）
      壊れ得る操作: 既存 `hostserver_program_probe` 契約試験（34 件）
      確認: `hostserver_program_probe --self-check`、`test_hostserver_program_live.py`、Linux/Windows `hostserver-program-live.py --scenario queue --repeat 2`、`DISPLAY=:98 aidev smoke`
      AC: AC1, AC2, AC3, AC4
