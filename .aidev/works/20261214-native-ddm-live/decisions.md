# Decisions: 20261214-native-ddm-live

- D1: DDM は `QRWTSRVR` 別ジョブのため `QTEMP` が共有されない。利用者許可に基づき認証ユーザー自身のライブラリー（`<USER>1` または `<USER>`）配下に一時 PF `TS5250DM` (`RCDLEN(20)`) を作成し、検証完了後に削除・不在確認まで必ず実施する。
- D2: 同一 `Client` の再利用を避けるため `CommandClient` と `DdmClient` の認証資格情報は独立に準備し、どちらも `Zeroizing` 所有のままで通信する。
