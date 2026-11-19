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

### T5 R1

CHECK: findings
FINDINGS: 1

- [should] 件数に余裕を持たせた条件で、保留フレームの合計バイト数ちょうどの受理と1バイト超過の拒否を独立に検査する。拒否後のEOFと画面失効も確認する — 根拠: `session/conversation.rs::hold`、`session/conversation/tests.rs` [conv:-]

### T5 R2

CHECK: ok
FINDINGS: 0

件数境界に加え、合計バイト数ちょうどの受理と1バイト超過でのEOFとして観測するソケット終端・現在画面の失効を点検しました。Clippyで検出した条件のネストも解消しました。

### T6 R1

CHECK: findings
FINDINGS: 1

- [must] 部分受信の絶対期限はreadだけでなく、同じ通信路で操作が選ばれた場合のwriteにも適用する。制御した途中送信で、期限による閉鎖と終端の先行公開を確認する — 根拠: `session/client.rs::run`、`session/conversation.rs::interact` [conv:-]

### T6 R2

CHECK: ok
FINDINGS: 0

途中受信、開始、待機AIDの最も早い期限を、通信を読み込む選択と入力処理の両方で共有します。途中送信を制御したテストで、閉鎖と終了結果がその期限内に発行されることを再確認しました。

### T7 R1

CHECK: findings
FINDINGS: 1

- [must] 資格情報の入力前に両欄のauto-enterを拒否する。最後の入力で発生するAIDを事後確認だけでは防げない — 根拠: `display_session_probe.rs::signon_fields`、`datastream/input/navigation.rs` [conv:-]

### T7 R2

CHECK: ok
FINDINGS: 0

資格情報を扱う前に両欄を検査し、個々の編集でもauto-enterを拒否します。合成フォームで両欄を個別に変え、検査追加前の失敗と追加後の通過を確認しました。同じ形の画面が観測されただけで認証拒否と判定する点も追加調査で見直しました。

## 正式検証中の対抗レビュー R1

- [must] 待機AIDの失敗通知が終端の公開前に届き得る — 根拠: `session/conversation.rs::dispatch_chunk`、`session/interaction.rs::PendingAid`、`session/client.rs::run` [conv:-]
- [must] 未完了SBの途中で表示モードの交渉を完了すると、元のSBを保持したまま途中受信の期限が更新される — 根拠: `telnet/engine.rs::process`、`session/conversation.rs::State::dispatch` [conv:-]

再点検で、すでに終端を公開した直後に所有タスクを止めると、内向きの未送信結果を回収せず失う経路を追加で指摘されました。会話を公開係より先に破棄するよう所有を構成し、通信路の終了待機より先に会話状態を破棄します。公開入口でREAD待機中にruntimeを破棄し、`Closed(WorkerStopped)` と `NotSent` を確認しました。修正後の独立点検は未解消の指摘0件です。
