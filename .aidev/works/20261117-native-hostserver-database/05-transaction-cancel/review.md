# レビュー — Databaseのtransactionと取消

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

型付き設定、既存の設定入口の挙動、送信値と最終分離レベルの照合、ackとechoの根拠を独立点検しました。

### T2 R1

- [must] 解放の実行を共通ownerへ移す際、既存のlocator応答判定の定義が脱落した。元の関数を復元し、KnownGone／診断の判定を保ったままclient構成を再検証した — 根拠: client/database/cleanup.rs::inspect_locator_free [conv:-]

### T2 R2

- [must] 応答判定の復元範囲に旧CleanupOwnerが入って型が二重定義になった。旧定義だけを除き、元の応答判定と新ownerの実行・予算保持をコンパイルと回帰で確認する — 根拠: client/database/cleanup.rs::CleanupOwner [conv:-]


### T3 R1

CHECK: ok
FINDINGS: 0

既存のcleanupを全体事前検査と同じ期限・作業予算へ結線したこと、commit／rollbackの応答と先行解放証拠の保持、送信後の不明時閉鎖を独立点検しました。


### T4 R1

CHECK: ok
FINDINGS: 0

実行と手動活性、明示境界での解除、設定変更の順序、全体予算と期限、各段階の応答保持、最終設定の確認、初期交渉の契約を独立点検しました。


### T5 R1

CHECK: ok
FINDINGS: 0

初期属性が提供したjob fieldの保全、準備元とpeerとサービスの照合、接続の消費、保持予算とログへの非露出を独立点検しました。


### T6 R1

CHECK: ok
FINDINGS: 0

guardの破棄順とepoch失効、古いticket、制御leaseと次業務操作の競合、保持予算、各DB入口での送信拒否を独立点検しました。


### T7 R1

CHECK: findings
FINDINGS: 1

- [must] 制御会話で使わない認証応答の所有を認可時に解放し、設定・取消処理には接続と必要な検査済み数値だけを渡すよう修正。


### T7 R2

CHECK: ok
FINDINGS: 0

不要な認証応答の解放後、専用接続の固定所有、制御IO、送信段階の照合、診断と終了の状態を再点検しました。


### T8 R1

CHECK: ok
FINDINGS: 0

対象と制御のpeer同期、先着・遅延とdrop、frameの部分write、期限、各接続の終了と後続SQL／LOB入口を独立点検しました。


### 横断点検

CHECK: ok
FINDINGS: 0

トランザクションの作業予算と部分応答、取消を使える会話の所有、各入口と後続要求の制限が8タスクを通じて一貫していることを独立点検しました。

## 正式レビュー

判定は承認。must、should、nitは各0件です。親の要件・設計と、8タスクの差分、両OSのテスト証跡を別コンテキストで照合しました。資源解放とトランザクション応答、取消受理、元のSQL結果、専用接続の終了を独立して保持します。取消の送信を試みた接続は再利用できず、未送信時には制御leaseの解放後に通常操作を続けられます。

正式テストの6,322件は構成別・再実行を含む合計です。実ホストでの取消の効果とrollbackによる復元、WindowsのSCSフォーカスは未確認として06と親の統合に引き継ぎます。既存の起動確認にSQL probeを加える作業は06で行います。
