# レビュー記録

## タスク点検ログ
- T1 round1: 独立点検0件。合成fixture再採取のbyte一致とUTF-16/幅/大文字化の境界assertを確認
- T2 round1: 独立点検0件。offline契約試験3件、fmt/clippy通過。BOM空白を除く変異で識別子契約が失敗し、復旧後成功。実行時依存ゼロをcargo treeで確認
- T3 round1: 独立点検0件。offline契約試験4件、fmt/clippy通過。CSV fixture31件に加え、seed5250、長さ0〜29、alphabet a/comma/quote/CR/LF/emoji/BOMの4096合成入力を原版compiled関数とscratch Rust runnerで比較して一致
- T4 round1: 独立点検0件。offline契約試験6件、fmt/clippy通過。seed5251、予約語/引用/コメント/BOM/NEL/emojiを連結した4096入力の分割と7整数長の28672要約が原版に一致。孤立surrogateをU+FFFDへ変える変異で要約契約が失敗し、復旧後成功
- T5 round1: 独立点検0件。offline契約試験7件、fmt/clippy通過。幅境界fixture540件が一致。certain判定をfull表へ置き換える変異で契約が失敗し、復旧後成功
- T6 round1: 独立点検0件。公開API/単位/未完了範囲を文書へ反映。親T8-1のみ完了とし、T9-1のOS最終確認とT8/T9全体は未完了を維持
- cross round1: タスクをまたぐ不変条件の独立点検0件
- T8 round1: usize明示の独立点検0件。既存契約7件とfmt/clippy通過。巨大入力そのものの実行は未検証

## ラウンド1
- [should][conv:-] `crates/base/src/csv.rs::parse_csv` のphysical_lineが既定i32となる。公開入力にサイズ上限を設けていないため、i32上限を超える改行でoverflowしうる。入力の添字と同じusizeを明示する / 対応: codingへ差し戻し、T8で修正（親の点検）。独立全体点検の追加指摘は0件
