# TN5250拡張グリッド罫線

Rustの表示モデルは、WTDのD9/60による横線・縦線・枠と目盛り、D9/61による矩形消去を扱います。描画指示の色と線種は、主構造からの継承を解決して保持します。

`Screen::grid()` または `PublicScreen::grid()` で罫線面を読み取れます。空画面では空配列です。罫線があれば、画面と同じ物理行・桁の順で各セルの上・下・左・右を `GridCell::stroke` で取得できます。隣り合うセルが同じ境界にそれぞれ線を引く場合は、両方の指定が残ります。片方を消すと、もう片方の位置と属性を確認できます。

同じ行・桁のCLEAR UNITでは罫線を保持し、画面寸法が変われば旧罫線を破棄します。D9/5Fは罫線面を消去しません。ソース確認ではACSの可視面に色・線種の違いが残りませんでした。CCSID37では合成WTDの罫線がACSの公開面へ出ないことも確認しました。Rustは妥当なホストの描画情報をこれらの条件でも保持します。

罫線付きの保存・復帰および内部退避は後続の対象です。その間は罫線を失う操作を `UnsupportedFeature::GridSnapshot` で知らせます。全消去後は通常の保存・復帰を使えます。拡張機能の申告、窓・選択欄・スクロールバー、Tauriの描画は別の作業です。

## 検証

```sh
cargo build -p ts5250-tn5250 --features client,printer --example replay_session_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
```

Windowsでは同じCargoコマンドをネイティブのRustで実行し、`target\debug\examples\replay_session_probe.exe --self-check` を使います。合成相手から届く文字と罫線を同じ公開画面で読み、指定色と線種を照合します。ホストやNode.jsは不要です。
