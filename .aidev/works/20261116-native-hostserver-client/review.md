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
