# レビューガイド — 語送りと複合Unicode継続欄

1. [欄定義](../../../crates/tn5250/src/datastream/field.rs)でFCWを受け取り、[保存・復帰](../../../crates/tn5250/src/datastream/saved.rs)で欄自身のフラグを往復します。無効な継続・保存定義の検査は書き戻し前に行います。
2. [語送り](../../../crates/tn5250/src/datastream/input/edit/wrap.rs)は単独欄の行と継続欄の登録境界を使います。[Unicodeの区間をまたぐ編集](../../../crates/tn5250/src/datastream/input/edit/unicode_chain.rs)は、移動先の実効列数と返送単位、DBCSの境界を満たす候補を作ってから確定します。
3. [返信](../../../crates/tn5250/src/datastream/reply/continued_unicode.rs)はUnicode頭の変更READを一つのTDにまとめ、実際に送るEBCDIC列も検査します。固定幅や文字の変換で値を欠く場合は返送を拒否します。
4. [公開TCPの検証](../../../crates/tn5250/tests/display_session.rs)は語送り後のカーソル、保存・復帰、加工と生の応答を検証します。[再生](../../../crates/tn5250/examples/replay_session_probe.rs)は復帰後の端末入力に対する返信を照合し、両OSでNode.jsなしのPATHから実行できます。

ACSとの実測差は [research.md](research.md) のF7・F9・F11、D9/70の機能申告は親のT10-18を参照してください。
