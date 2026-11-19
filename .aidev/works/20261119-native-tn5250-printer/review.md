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
