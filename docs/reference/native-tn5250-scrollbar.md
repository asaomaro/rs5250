# TN5250スクロールバー

RustのTN5250表示コアでは、D9/53の独立した縦・横バーと、D9/50の選択欄に付く縦バーを扱います。D9/5Bは、指定したSBAのバーを公開一覧と専用READから外します。付属バーを外した場合、親選択欄の応答にはスクロール量が引き続き含まれます。画面末尾の有効な横バーは、FFTの登録に必要なセル数が足りない場合も画面に描画します。

独立バーは `Screen::scrollbars()` と `PublicScreen::scrollbars()`、付属バーは `selections()` の各選択欄から取得します。表示上のつまみは `thumb_offset` と `thumb_length` にあります。ドラッグでつまみが変わっても、ホストが指定した最初の行・列は次の定義まで保持します。

`DisplaySession::submit` に画面の版と `InputAction::ScrollbarClick` または `InputAction::ScrollbarDrag` を渡します。独立バーのクリックとドラッグの座標は、バーの方向に沿ったゼロ始まりの物理オフセットです。付属バーのクリックは `InputAction::SelectionScroll` を使い、ドラッグは `ScrollbarTarget::Attached` で選択欄を指定します。新しい画面が公開された後に古い版で操作すると、`StaleDisplay` が返ります。

縦バーはF4/F5、横バーはD9/DAを使います。クリック量は矢印1行または1列と、宣言されたページ寸法です。ドラッグ量は4バイトで、ホストから位置更新が来る前に連続して動かした場合は負の値も返します。独立バーと付属バー自身の変更は各バーのSBA、付属クリックの変更は親選択欄のSBAで返します。横バーの完了位置はリリースした表示列から求めます。同じつまみ位置でドラッグを完了すると、バーを描画して量と変更フラグを維持します。

N5SFの全件・部分復帰は、独立と付属の構造、量、つまみ位置を保持します。部分復帰では独立バーの物理面は保存領域に従い、現役の付属バーは親選択欄と一緒に再描画します。SysReqの解除では退避した物理面を戻し、ネット復帰で更新されたバーの構造は維持します。

## 検証

```sh
cargo test -p ts5250-tn5250 --features client --test display_session --offline --locked public_scrollbar_uses_one_display_generation_and_restores_signed_read
cargo build -p ts5250-tn5250 --features client,printer --example replay_session_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
```

WindowsではネイティブRustで同じテストとビルドを実行し、`target\debug\examples\replay_session_probe.exe --self-check` を使います。公開TCPセッションでクリックと連続ドラッグを送り、保存後に負の増分が同じ4バイトで返ることを検証します。再生は画面・罫線・窓・選択欄・独立バーの復帰を確認します。

ACSとの照合はCCSID 37・939の合成セッションで実施しました。専用DSMのIBM iでの発行とネイティブGUIでの実ポインター操作は未確認です。拡張機能の申告、実画面のドラッグ中の描画、Tauri入力への結線は後続です。
