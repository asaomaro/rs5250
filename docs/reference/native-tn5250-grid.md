# TN5250拡張グリッド罫線

Rustの表示モデルは、WTDのD9/60による横線・縦線・枠と目盛り、D9/61による矩形消去を扱います。描画指示の色と線種は、主構造からの継承を解決して保持します。

`Screen::grid()` または `PublicScreen::grid()` で罫線面を読み取れます。空画面では空配列です。罫線があれば、画面と同じ物理行・桁の順で各セルの上・下・左・右を `GridCell::stroke` で取得できます。SysReqから異寸の画面へ戻ったとき、退避時の物理位置を保つために固定した辺は `GridCell::anchored_stroke` で取得できます。同じセルと方向に両方の辺があれば、それぞれの色と線種を取得できます。

同じ行・桁のCLEAR UNITでは罫線を保持し、画面寸法が変われば旧罫線を破棄します。D9/5Fは罫線面を消去しません。ソース確認ではACSの可視面に色・線種の違いが残りませんでした。CCSID37では合成WTDの罫線がACSの公開面へ出ないことも確認しました。Rustは妥当なホストの描画情報をこれらの条件でも保持します。

全画面と部分領域の保存は、Rust端末が作った応答をホストから戻す `N5SF` v2 で往復します。ホストが定義した罫線面は全体を保持し、可視面は文字と同じ範囲で保持します。WECの解除は退避した行、SysReqの解除は退避した可視面を戻します。途中にネットワーク復帰があった場合、ローカル解除の後で次のホスト命令が完了すると、ネットワーク復帰で受け取った罫線が再び可視面に反映されます。

拡張機能の申告、窓・選択欄・スクロールバー、Tauri上の罫線描画は後続の対象です。

## 検証

```sh
cargo build -p ts5250-tn5250 --features client,printer --example replay_session_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
```

Windowsでは同じCargoコマンドをネイティブのRustで実行し、`target\debug\examples\replay_session_probe.exe --self-check` を使います。合成相手がRustの保存応答を戻した後、公開セッションで文字・罫線・色・線種を照合します。ホストやNode.jsは不要です。

`cargo test -p ts5250-tn5250 --test display_grid --offline --locked` では、ACSと同じ合成フレームで取得した可視面のセル数とハッシュを、Rustの公開画面と照合します。全画面・部分保存、WECの同一レコード、SysReqの解除を含みます。今回の罫線付き保存は合成対向での検証で、IBM i実機への専用DSM発行は未確認です。
