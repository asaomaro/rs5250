# レビュー — Databaseの検証資産

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

入力の完全な受理、固定シナリオ、既存の認証設定・秘密所有者の利用、出力予約と接続先や入力値を出力しないことを独立点検しました。


### T2 R1

CHECK: ok
FINDINGS: 0

事前に符号化した固定SQL、markerの再利用、1行と終端、型の検査、資源の解放、確認済み件数とエラーの扱いを独立点検しました。


### T3 R1

CHECK: ok
FINDINGS: 0

初期しきい値、BLOBとSBCS CLOBの型とバイト単位、書き込み後の長さ、ロケーターの失効、閉じた入力とループバックの証跡を独立点検しました。


### T4 R1

CHECK: findings
FINDINGS: 1

- [must] 不在確認では主応答と主SQLCAを照合し、後続の矛盾する負診断も拒否するよう修正。


### T4 R2

CHECK: ok
FINDINGS: 0

主応答とSQLCAを照合し、矛盾を未確認のまま保持する修正を再点検しました。作成確認後の同一会話、独立した取消の専用接続、元SQL結果と個別の終了状態を確認しました。


### T5 R1

CHECK: ok
FINDINGS: 0

既存Programの動作、同OSの子プロセス所有、入力バッファ、初回失敗時の停止、秘密を含むパイプの扱いと閉じたSQL応答を独立点検しました。


### T6 R1

CHECK: findings
FINDINGS: 1

- [must] DECLARE成功後のstatement解放失敗では作成確認済みで完了件数0となるため、受理して合成peerで検証するよう修正。

### T6 R2

CHECK: ok
FINDINGS: 0

作成と削除の肯定後に解放応答を失った場合の確認状態、操作数、ハーネスの受理を再点検しました。


### T7 R1

CHECK: findings
FINDINGS: 1

- [should] トランザクション境界の資源解放と再準備を公開手順に追記。

### T7 R2

CHECK: ok
FINDINGS: 0

事前ビルド、Linux/Windowsの検証入口、実機設定、境界後の資源寿命、未確認の範囲を再点検しました。

### T8

CHECK: ok
FINDINGS: 0

mode1とは別のmode2の観測、後続件数、閉じたRust・Pythonの証跡、未分類応答での停止を独立点検しました。

## タスク横断の独立点検

CHECK: ok
FINDINGS: 0

固定シナリオの受理と出力、既存のプロセス所有、失敗時停止と秘密の扱い、通常試験と公開手順を通して整合を確認しました。

## 正式レビュー

判定は承認。must、should、nitは各0件です。親の要件・設計を7タスクの変更、LinuxとWindowsの正式試験、公開手順と独立に照合しました。合格6,362件は両OSの構成別と再実行を含みます。実ホストのSQL動作とWindowsの実端末操作は親の統合で扱います。
