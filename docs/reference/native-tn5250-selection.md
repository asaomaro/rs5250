# TN5250拡張選択欄

RustのTN5250表示コアは、D9/50で指定された単一選択欄、複数選択欄、メニューバー、プッシュボタン、付属スクロールバーを扱います。D9/58は対象の選択欄を取り除きます。ホストの定義に従ってキー、指示子、選択状態、READ応答を更新します。Erase Inputは現役欄の選択を解除し、欄に設定されたMDTを保持します。

`Screen::selections()` と `PublicScreen::selections()` は現役欄の一覧です。各選択肢の本文は `text_start` と `text_length` が指す `PublicScreen::cells()` にあります。非表示属性は公開セルに適用されます。`selection_focus()` はフォーカス中の欄と選択肢の添字を返します。公開一覧の添字は、それを取得した画面の版と一緒に使います。

`DisplaySession::submit` に `Interaction::Input(InputAction::Choose { field, choice, action })` と画面の版を渡すと、`ChoiceAction` に応じて選択、解除、確定ができます。付属バーの上下矢印とページ送りは `InputAction::SelectionScroll` を使います。ホスト画面や先行入力で版が更新されると、古い版の操作は `StaleDisplay` になります。

自己保存のN5SF v2は現役の選択欄と選択状態を保持します。部分保存を復帰すると、指定領域外の現役欄もラベルを再描画します。SysReqを解除すると退避していた文字とカーソルが戻り、ホストへのREADは現役の選択欄を使います。

## 検証

```sh
cargo test -p ts5250-tn5250 --features client --test display_session --offline --locked public_choice_actions
cargo build -p ts5250-tn5250 --features client,printer --example replay_session_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
```

WindowsではネイティブRustで同じテストとビルドを実行し、`target\debug\examples\replay_session_probe.exe --self-check` を使います。ループバック試験は公開セッションの選択操作を送り、標準欄、選択欄、標準欄の順で返るREADを保存の前後で比較します。再生試験では文字、罫線、窓、選択欄が同じ自己保存から復帰することを確認します。

ACSとの照合はCCSID 37と939の合成記録です。IBM iの専用DSMでの確認、拡張機能の申告、Tauri上の選択欄の操作は後続です。独立バーとドラッグの公開入力は [TN5250スクロールバー](native-tn5250-scrollbar.md) を参照してください。
