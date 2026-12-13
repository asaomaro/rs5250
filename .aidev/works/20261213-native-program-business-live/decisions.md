# Decisions: 20261213-native-program-business-live

- D1: `T11.program-business-linux` / `T11.program-business-windows` の専用対象として、既存 `hostserver_program_probe --scenario queue` が実装済みのジョブ固有 `QTEMP/VERIFYQ` 型付き CL 操作（作成・3 サイクル送受信・空待機・削除・不在確認）を採用する。共有状態を変更せず、`AGENTS.md` の安全境界を完全に満たす。
