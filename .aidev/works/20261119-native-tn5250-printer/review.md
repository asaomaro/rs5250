# レビュー — TN5250プリンターセッション

## 上流点検

requirements、architecture、tasksの内部点検は指摘0件です。design R1の `Cancel` 後の応答と再開の不足を修正し、R2は指摘0件です。

対抗設計レビューはEOJ保留の取消応答、SCSの途中末尾、トークンの一回消費、ローカル帳票IDとホストスプールの混同を指摘しました。保留元のNO_ERRORを先に返す、途中末尾を正規完了から外す、出力判断と送信結果を別に観測する、IDを会話内に限定する仕様を反映しました。根拠はD2、D3とresearch F10/F11です。

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

ACSの開始・応答測定とRustの数値fixture、先行ジョブを守る構文・予算の境界を確認しました。

### T2 R1

CHECK: ok
FINDINGS: 0

既存 `decode` の結果とSPCC、途中末尾を報告する別の入口、EOJ/CLEAR/HPTの出力、既定featureの依存を照合しました。

### T3 R1

CHECK: ok
FINDINGS: 0

同じソケットの起動・認証・ジョブ・返信、途中受信の寿命と、異常時に再使用を拒否する通信路を確認しました。低水準で1件のジョブ返信を所有し、アプリの操作権と出力待ちのEOF監視をT4に残します。

### T4 R1

CHECK: findings
FINDINGS: 1

- [must] 保留を開始する同じ受信に残った未完了Telnetデータも、操作権の発行前に保留容量へ加える — 根拠: `printer/connection.rs::begin_hold` と `TelnetEngine` の未完了データ所有 [conv:-]

### T4 R2

CHECK: ok
FINDINGS: 0

保留開始時と各受信の、未完GDS/SB・認証計画と保留入力の所有量も上限へ照合しました。同一受信で試験し、操作権もEOJ応答も出ないことを確認しました。

### T5 R1

CHECK: ok
FINDINGS: 0

両OSのNode無しでの公開入口、固定の合成確認、起動準備とsmokeの同期を確認しました。実機・物理出力は合格に含めません。

## 正式レビュー

対象は `6f6070f..cc5e715`、親の受け入れ基準と正式検証の記録です。五つの基準を設計、タスク、テスト結果と照合し、`aidev coverage` の欠落は0件でした。独立対抗レビューで、受信・出力判断・返信の順序と、途中受信の容量、出力トークンの一回性を点検しました。

既定featureの通常依存はbaseとebcdicです。SCSは明示的な `printer` で追加され、ネットワークは `client` を要します。試験に含めた合成帳票と未確認の実機プリンターを区別しました。正式レビューの指摘はmust 0、should 0、nit 0です。
