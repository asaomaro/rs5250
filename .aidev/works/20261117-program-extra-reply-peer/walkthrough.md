# レビューガイド: Program余剰返信peer

## 変更概要 / 目的

既存Extra faultだけの検証相手を、次要求を完全受信する形からprefix＋閉鎖観測へ変更した。製品srcの変更はない。次要求はPossiblySentなので、0/partial/fullのいずれでも閉鎖できる。

## 重要ポイント

product/test snapshot `2c21a62` の `crates/hostserver/tests/program_probe/fault_peer.rs`。

- :13 observe_queued_request — 最初は4byteのlength、以後は宣言全長＋1まで。届いたID/correlationを直ちに照合し、追加1byteを受けたら拒否する
- :73 remaining_time / :81 queued_request_then_closed — 各read前に全体5秒deadlineの残時間をsocketへ設定する。full requestだけでは成功にせず、次のreadで閉鎖を確認する
- :295 Extra枝 — この枝だけ新adapterを使う。通常peerの完全request、typed error、no_second_acceptは保持する
- :582 合成oracle — literal27byteの全prefix、誤byte/宣言長/余剰、合成clockで閉鎖直前までの期限を反証する

```mermaid
flowchart TD
    A[次のread前に残時間を検査] --> B[有界read]
    B --> C{観測結果}
    C -->|既知byte不正・余剰・非閉鎖error| D[検証失敗]
    C -->|有効prefix| A
    C -->|EOF・reset等| E[閉鎖確認]
    A -->|期限到達| D
```

## リスク / 確認したい点

一般peerを緩める変更へ広げないこと。8意味変異、両OSProgram24/Node無し24、Linux full372/522/doc24とsmoke5を確認済み。実ホスト/Windows GUI/新SQL属性の成功ではない。T2は別workで復元し最終検証を行う。
