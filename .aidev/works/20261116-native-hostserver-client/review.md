# レビュー記録

## タスク点検ログ
T1 R1/R2: 正確性・規約適合の独立点検は指摘0。公開手順への同期はrootの追加探索で行いD9に記録した。正式reviewは未実施。

T2 R1: pure mapper/fixture移動の正確性・規約適合点検は指摘0。

- [should][conv:-] T3 R1 `client/bootstrap.rs::attributes`: 同期decode後にhandshake stageの期限を失っていた / 対応: 修正済: checked_decode前後の同一絶対期限、制御遅延回帰、guard除去変異、両OS各68試験/Node-freeを確認（D17）

- [should][conv:-] T3 R2 `client/config.rs::Deadline::run` / `transport.rs` TLS stage: 非yieldの最終pollが期限後に成功し得た / 対応: 修正済: 共通run成功後の同一期限確認、遅い成功結果の実socket破棄回帰/guard除去変異、両OS各69試験とNode-freeで確認（D19）。上限2roundのためR3無し、正式reviewへ引継ぎ

T4 R1: 認証/Connection/RNG/終了訂正と数値owner移動の独立点検は指摘0。Linux/Windows各81試験、同Node無しreplay、pure54、12変異を確認。実機認証は未確認、T7へ継続する。

T5 R1: 追加8試験と構造説明の同期の正確性・規約適合は指摘0。6変異をruntime検出して復元。本体の規則変更無し、正式reviewは未実施。

T6 R1: strict compiled probe/秘密所有/事前検証/出力予約と6blackbox＋3private試験の独立点検は指摘0。両OS98/pure54、同13成果物のNode無しreplay、8変異を確認。実機と正式工程は後続。

T8 R1: 原典/実機で反証されたdate exact7の訂正、最低7prefix/全尾部借用、33数値条件/全5level consumerの独立点検は指摘0。両OS99/pure55/同13成果物Node無しと6変異を確認。実機再確認/正式reviewはT7以降。

T7 R1: 公開手順/現行提供範囲と両OS・live・Node無し・起動検証receiptの独立点検は指摘0。正式test/review/deliverと親チェックは後続。実機本文/秘密は追跡せず、初期失敗を保持した。

Cross R1: bootstrap/transport/期限・lease・raw0/通常相関・factor能力・probe事前検証/秘匿・date尾部と両OS receipt母集団の横断不変条件は指摘0。個別task findingsへ加算しない。

## 正式review ラウンド1

対象: coding差分24a4fd0..71e63afと正式test記録。rootが5観点を点検し、別context2体がI/O ownerとpure/probe/記録を独立に補助した。利用可能な組込みcode review toolはmetadata検索で見つからず、generic手順を使用した。一次資料/実機照合はrootだけが担当した。

| 観点 | 結果と根拠 |
|---|---|
| 要件適合 | 6AC/8task、coverage gap0。test-result.mdの全ACを現物/API・両OS・実機・制約へ対応させた。H0のdate exact7仮定はSource/実測で撤回し、T8を反映 |
| 価値適合 | 既定pureを保ったまま新規native consumerが認証付き接続と固定失敗分類を利用できる。Node API/互換・移行を増やさず、業務/GUI/上位信頼境界の後続責務を具体化 |
| 正確性 | DNS scope/limit確定、bounded frame/aggregate、lease Drop、raw0/通常counter、peer固定/元TLS名、factor能力、RNG/KDF/decode前後の同一期限、送信後秘密破棄、probe完全事前検証/最大出力を再読。独立2体とも新規指摘0 |
| 規約適合 | pure/I/O feature分離、stderr/固定error、明示秘密borrow/非Clone、ACS原典/複数実測と履歴の訂正、環境識別子非追跡、個別点検/local commitと未確認の限定を確認 |
| 保守性 | protocol byte ownerはpure、I/Oはclient、構成/予算/lease/typed bootstrap/probeを分離。fixture単一ownerとprovenance、whyコメント、公開手順と導線を確認。未使用business skeleton/汎用byte公開なし |

T3のtaskcheck R1/R2で修正済みのpost-decode stage期限とDeadline::run成功後guardを現物で再確認した。解消済み2shouldは正式review件数へ再掲しない。Cross R1は別母集団として指摘0。

正式R1: must=0 / should=0 / nit=0。未解決指摘なし。日付尾部意味、実機TLS/mac、Windows OS起因partial write、OS IME/clipboard/実印刷/長時間運転/業務UIの未確認はtest-result/public docの限定を維持する。大きな差分と複数owner/非自明な制御flowに該当するためwalkthrough.mdを作成した。
