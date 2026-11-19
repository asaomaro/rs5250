# タスク — IBM i データ待ち行列

## 実装と試験の方針

接続を所有する同じサービスの上に、属性・共通応答、参照と消費、変更、ビルド済み検証を積む。閉じた応答判定とソケットを一緒に検証するため、独立workへの再分割は行わない。各実装タスクの独立点検、両OSの検証、`aidev verify --strict` とローカルコミットを終えて次へ進む。

固定対向で正と異常、境界、期限と取消、複数の変更を検査する。実機はACSの2経路とネイティブ両OSを反復し、専用対象の条件が揃った範囲を記録する。

## タスク

- [x] T1: 明示した行列名・CCSIDと認証済みData Queueの初期交換を実装する
      対象: `crates/hostserver/src/data_queue/{mod.rs,wire/mod.rs}`、`client/{connection.rs,data_queue.rs}`、固定対向。D1・F1・F5。
      依存: なし
      AC: AC1, AC4, AC5, AC6
      検証: 0xe007、要求6と応答10、RC・リリース・水準、サービス・相関、物理枠、期限・取消、両OS。ネイティブ実機の初期交換。
      結果: Linux／Windowsネイティブ各984件、失敗・無視0、追加6件。LinuxのNode.js無し実機の新規2回、独立点検0件。

- [x] T2: 属性・共通応答と安全な会話返却の境界を実装する
      対象: `crates/hostserver/src/data_queue/{attributes.rs,wire/attributes.rs,wire/mod.rs}`、`client/data_queue.rs`、固定対向。D1・D2・F2。
      依存: T1
      AC: AC1, AC4, AC5, AC6
      検証: 属性各欄・順序・最大長・キー境界、0x5000の正確な診断位置、既知不在と権限、交渉・構文・未知、別相関・異常後の退役、両OS。
      結果: Linux／Windowsネイティブ各991件、失敗・無視0、追加7件。LinuxのNode.js無し実機の新規2回で不在拒否と接続再利用、独立点検0件。

- [x] T3: peekとreceive、キーと待機・本文の判定を実装する
      対象: `crates/hostserver/src/data_queue/{entry.rs,wire/entry.rs}`、`client/data_queue.rs`、固定対向。D2・D3・F2・F3。
      依存: T1, T2
      AC: AC2, AC4, AC5, AC6
      検証: 非キーと全検索、待機0・正・-1、peekと消費、送信者、上限・重複・空と有効な0バイト、期限と取消後の再送抑止、両OS。
      結果: Linux／Windowsネイティブ各997件、失敗・無視0、追加6件。LinuxのNode.js無し実機で不在属性後の非消費peekとローカル終了を新規2回、独立点検0件。

- [x] T4: 送信・新規作成・消去・削除の明示要求を実装する
      対象: `crates/hostserver/src/data_queue/{mutation.rs,wire/mutation.rs}`、`client/data_queue.rs`、固定対向。D2・D4・F2・F4。
      依存: T1, T2, T3
      AC: AC3, AC4, AC5, AC6
      検証: 全テンプレートと権限・説明の事前検査、0xf000、既知拒否、偽肯定・期限・通信断、消去対象を明示、再送無し、両OS。
      結果: Linux／Windowsネイティブ各1003件、失敗・無視0、追加6件。固定対向で全変更と効果不明、独立点検0件。新規実機の変更は未確認。

- [x] T5: ビルド済み公開検証入口と両OSの読み取り専用実機を整える
      対象: `crates/hostserver/examples/hostserver_program_probe`、`crates/hostserver/tests/program_probe`、`scripts/hostserver-program-live.py`、`scripts/hostserver_program/contract.py`、`docs/reference`、検証証跡と親台帳。D5・F1〜F5。
      依存: T1, T2, T3, T4
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: Node.js無しのLinuxとWindowsネイティブ、新規各2回の不在属性・同じ接続で非消費peek・ローカル終了。閉じた入出力、失敗後の反復停止、実機未確認範囲と合成結果。
      結果: Linux／Windowsネイティブ各1005件、失敗・無視0、追加2件、Python契約各31件。Node.js無しの新規実機各2回、独立点検0件。
