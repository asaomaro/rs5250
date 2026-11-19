# レビュー — TN5250表示セッションとネットワーク接続

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

独立点検で、能力の構成値、D9/72の宣言長、senseの末尾順、受信上限と異常時の所有状態を照合しました。

### T2 R1

CHECK: ok
FINDINGS: 0

独立点検で、Telnetモードの順と予算、入力で採番した待機AID、READへの対応とホストによる復元・解除の来歴を確認しました。

### T3 R1 / R2

CHECK: ok
FINDINGS: 0

独立点検で、共有DNSの後始末と配置、TLSの照合と再試行境界、途中送信の所有、R2の `Arc<PreparedDns>` の寿命を確認しました。Clippyのサイズ指摘はR2で修正しました。

### T4 R1

CHECK: findings
FINDINGS: 1

- [must] Sessionで正の能力返信を生成する前に `DisplayLimits::max_reply_bytes` を適用する。上限13で81バイトのD9/70を送る経路を合成peerで拒否し、終端と画面の非公開を確認する — 根拠: `session/conversation.rs::forward_effects`、`datastream/limits.rs` [conv:-]

### T4 R2

CHECK: ok
FINDINGS: 0

正の能力返信の論理GDS長を生成前に検査し、上限から外れた場合は送信と画面公開を行わず終端する点を再点検しました。長さの算出は作成経路と共有します。
