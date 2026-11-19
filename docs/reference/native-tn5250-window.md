# TN5250拡張窓

Rustの表示はD9/51の窓作成、D9/52のカーソル制限解除、D9/59の窓削除を処理します。窓の順序と現在の制約参照は別々に扱います。窓を削除した後も、それまでに書かれたセルは保持されます。CLEAR FORMAT TABLE、CLEAR UNIT、CLEAR UNIT ALTERNATEとD9/5Fは窓を消し、SOHは窓を保持します。

`Screen::windows()` と `PublicScreen::windows()` で作成順に取得できます。 `active_window()` は現在の対象の添字です。D9/52で制約を解除した後は添字が保持され、窓の `cursor_restricted` が無効になります。タイトルとフッターは物理セルの位置と長さを返します。本文は `PublicScreen::cells()` から参照すると、非表示属性を適用した結果を得られます。外側属性が非表示の場合、公開窓の枠文字は EBCDIC 空白になります。

窓のセルは現在の画面桁数を行ピッチにした物理領域です。右端をまたぐ指定と幅・深さ0を扱います。矢印の補正は現在の制約窓の中から動くときに適用します。右端をまたぐ窓では、ACSと同じ計算で補正先が窓の判定範囲外になることがあります。

完全に読める不正な窓オーダーには否定応答を返し、同じレコードの正常な先行オーダーを保持して後続を終了します。全画面・部分のN5SF v2は窓と制約参照を保持します。部分保存の領域外では現在の文字を維持します。SysReq中にホスト復帰で更新した窓は、解除後も有効です。

## 検証

```sh
cargo test -p ts5250-tn5250 --features client --test display_window --offline --locked
cargo build -p ts5250-tn5250 --features client,printer --example replay_session_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
```

WindowsではネイティブRustで同じビルドを実行し、`target\debug\examples\replay_session_probe.exe --self-check` を使います。合成相手を使い、公開セッションが窓の否定応答を返した後に次のフレームを処理し、矢印入力を受け付け、罫線と窓の自己保存を往復させることを検証します。

ACS原典、今回のCCSID 37・939の合成観測、移行元の実機観測を照合しました。今回のIBM iでの専用DSM発行は未確認です。拡張機能の申告、Tauriでの窓の描画は後続の対象です。拡張選択欄の表示コアと公開入力は [TN5250拡張選択欄](native-tn5250-selection.md) を参照してください。独立バーとドラッグは [TN5250スクロールバー](native-tn5250-scrollbar.md) を参照してください。
