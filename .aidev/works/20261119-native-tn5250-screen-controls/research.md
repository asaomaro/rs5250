# 調査 — TN5250の画面印刷と拡張画面制御

## 調査の問い

- 画面印刷の通常・拡張属性・罫線の形式は何か。現在の共通フォーマッターでどこまで応答できるか。
- 窓向けWECがカーソル、画面の指定行、次の命令、復帰と入力をどう扱うか。
- 強調のFCWはどの欄で有効になり、利用者の移動、継続欄、画面READと保存にどう現れるか。
- これらの制御と既存の能力をどこから検証できるか。

## 判明した事実

- F1. IBMのQuery 5250 Device capabilities byte 4 のbit 6は、窓・選択欄・バーと、解除・カーソル制限解除、画面印刷、拡張属性付き画面印刷、窓向けWEC、部分保存と復帰、継続・進行・強調・ポインターFCWをまとめて申告する。bit 7は窓向けWECを個別に示す。D9/70のオフセットとACSの既存比較は前workのF7とF8。 [IBM Query 5250 API](https://www.ibm.com/docs/en/i/7.5.0?topic=q-query-5250-qsnqry5250)
- F2. ACS `DS5250::processCommand` は0x62/0x66を `processReadScreen`、0x64/0x68を `processReadScreenEA` に渡し、印刷指定を引数で区別する。平面の上位バイトを読み出す通常処理と、下位のホストバイトを使う印刷処理が分かれる。合成の単幅文字で0x62と0x66、0x64と0x68を各CCSID・寸法で比較すると、それぞれワイヤ全体が一致した。拡張型はNLSの制御と行終端を含む。既存のNLS・終端の測定は `20261115-native-display-input` のF9・F42。
- F3. 0x6A/0x6Cは先頭5バイトの後に行番号、行長、罫線長（16ビットBE各1個）、罫線本体、行本文を置く。0行目は罫線がある場合にだけ現れ、0x6Cは行終端も付ける。内部行の罫線を行本文の直前に送り、最終行は罫線長0。ACS `getHorizontalGridInfo/getVerticalGridInfo` は `2B FD`、長さ、0、0、種類（横0x80、縦0x40）を先頭にし、横は連続区間の始点と最初の空桁、縦は存在する各桁を1基準で置く。横が右端まで続いたときは画面の幅を終点とする。row0の横1・3かつ縦5では、`2bfd0600008001032bfd0500004005`。GDSから印刷要求を送り、別の入口でACSの印刷組み立てを呼んだ両経路で、この行と次行の結果が一致した。根拠は `DS5250::processReadScreenToPrintWithGridline/processReadScreenToPrintWithGridlineEA` と合成キャプチャ。
- F4. 0x6Cの終端バイトの二重化を含むACS送信分と、既存Rustの論理GDSを区別する。ACSの罫線ブロックは色と線種の値を持たず占有桁だけを表す。132桁の交互水平・全桁縦線では、ACSが罫線情報の長さを符号付きbyteで比較し、どちらのブロックも除外した。80桁では同じ占有パターンを含む。Rustの `reply.rs::visit_screen` は現状0x6A/0x6Cで常に罫線長0を返す。DDSの元の色と線種、物理表示の所有は `screen/grid.rs::GridCell` と `Frame::visible_grid` が保持する。
- F5. `DS5250::processWriteErrorCode` は0x22で指定した先頭・末尾の桁、SOHのメッセージ行、任意の先行ICを使う。最終行かつ先頭桁が1より大きい例では書き込み位置は行頭。SOHで6行目を選ぶと同じ要求の入力結果は先頭指定桁から始まった。0x22の直後の0x62は一度正常返信した。通常解除とResetの両方で元のバイトを復帰した。逆順の桁でACSはエラー状態を作り、一部のバイトも変更した。Rustは範囲の妥当性を先に検査する。入口は `control.rs::write_error` と `SavedMessage`、`input/dispatch.rs::clear_error`。既存の短い0x22と切り詰め拒否の試験は `tests/display_short_message.rs`。
- F6. FCW 0x89の低5ビットが強調表示属性、0x20がカーソルの消灯を指定する。ACS `Field5250` は通常欄に消灯を指定すると無効にし、I/O欄では受け付けた。合成で0x890Dを使うとクリック先が属する欄の属性桁が0x2dになり、欄を離れると0x20へ戻った。0x892DとI/O欄ではアクティブ表示とカーソル消灯がオンになり、クリック位置を保持する内部変数とは別に公開カーソル位置が欄頭へ移った。通常欄に同じ0x892Dを使った場合には強調されなかった。 `PS5250::processSelectionCursorInHiLightField` と `Field5250::checkFieldValidity/isHiLightField`。 [IBM Set Field API](https://www.ibm.com/docs/en/i/7.4.0?topic=q-set-field-qsnsetfld)
- F7. 第一段にFCW 0x890Dを持つ継続欄は、第二段にクリックしても両段の属性が0x2dになった。表示READにもアクティブな属性が含まれた。 `PS5250::processSelectionCursorInHiLightField/restoreAttributesForHiLight/getBuffer`。Rustの `field.rs::start_field` には0x89が無く、`projection.rs::project` は宣言された非表示欄を別にマスクする。保存は `saved.rs` の固定欄レコードと厳格な拡張テーブルを用いる。
- F8. D9/51・52・59、D9/50・58、D9/53・5B、D9/5F、部分保存と復帰は既存の各workに実装と合成TCPの測定を持つ。FCW 0x86と0x88は `field.rs::start_field` から既存の区間・進行処理へ入る。D9/55とFCW 0x8AはT10-16で正式検証済み。D9/70の全体の申告判断はT10-18へ引き継ぐ。

- F9. 強調の全画面・部分ネットワーク保存とSysReqのローカル退避では、現在の強調と復帰して移動した後の元の属性の両方を保持した。I/O強調も全画面の復帰でアクティブだった。継続の末尾だけを指定した例は点灯せず、頭から指定する場合だけ連鎖を強調した。元の欄属性が0x27の例ではACSのホスト平面が0x2dに変わり、移動で0x27に戻った。Rust側は既存の非表示宣言からマスクを保持できる（`projection.rs`）。隠されたI/Oカーソルで右へ進むと欄の終端から次を選び、下へ進むと元の入力位置の桁を使う。論理 `processCursorMoveEx` は移動だけ行い、後段の強調解除まで呼ぶ `keyDown` とは責務が異なる。 `Save5250Net::saveInformation/restore`、`PS5250::processCursorMove/processSelectionCursorInHiLightField`、測定JSONの focus 44件。
- F10. CCSID 939でNLS開始・終了を含む行を送り、0x64と0x68の拡張返信が一致した。同じ行の0x6Cは15バイトの罫線を先に置き、NLSの開始を0x42の前、終了を0x81の後に置いた。0x6Cの論理行長は28。両寸法の計6件と独立再実行が一致した（同JSONの nls）。

- F11. ホストICとMCは、0x89を指定した欄の位置へ動かすと属性をその時点で0x2dへ変えた。後から欄を離れると0x20へ戻った。WCC後にカーソルを動かした際の経路は DS5250::processCommand の完了部と PS5250::processENPTUISelectionCursor。追加8件で両寸法・CCSIDが一致した。
- F12. 押下でD9/55のマーカーを出す経路と、PS5250::setPushButtonGridLine で同じ辺を置く経路から、いずれも0x6Aの行4に横・縦の0x0Aと0x0Bが出た。ボタンとマーカーはDS5250の印刷側で同じplaneに存在する。両寸法・CCSIDの8件と再実行が一致した（同JSONの marker）。

- F13. I/O欄を選び直すとカーソルは欄頭で非表示になり、左は欄頭の2桁前、上は入口の桁から1行上へ移った。I/Oの継続欄は第二段から選んでも第一段をカーソル位置とし、両段が強調された。窓向けWECのICは位置を変えても、強調欄とカーソル非表示を維持した。Reset後もその状態で、上キーはエラー位置からではなく強調欄への入口位置を使った。位置を変えないWTDと同じ位置を指すIC付きWTDのどちらも強調を解除した。ピクセルと行・桁、キー入口と直接移動から選択処理を最後まで呼ぶ経路で確認した。根拠は PS5250::processCursorMove、ECLPS::GetCursorVisible、DS5250::processWriteErrorCode、同JSONの caret 28件。

## 測定範囲

24×80と27×132、CCSID 37と939で162件。押下相当の入力はピクセルと行・桁、エラー解除はPSの解除とReset、罫線は公開設定と直接平面設定を使い分けた。独立JVM再実行の全162件と一致した。返信の長さ、ハッシュ、先頭、末尾、強調属性位置と各ケースは `verification/acs-screen-controls.json` にある。現在のPUB400専用DSMからの発行、macOS実機は未確認。

## 実装アンカー

- 画面返信のワイヤは `crates/tn5250/src/datastream/reply.rs::visit_screen/screen_read/generate`。 `Frame::visible_grid`、`GridCell::displayed_at`、既存の予約済みカウントと出力を参照する。
- 窓向けWECは `control.rs::write_error/SavedMessage/acknowledge`、SOHは `write.rs::soh`。公開セッションとWEC試験は `tests/display_short_message.rs` と `tests/display_session.rs`。
- 強調は `field.rs::start_field` と `FrameField`、欄探索と移動は `input/edit.rs`、`input/navigation.rs`、`continued.rs`。公開画面と状態は `projection.rs` と `InputStatus`。欄属性の保存と復帰は `saved.rs` と `input/sysreq.rs`。

- F14. 独立レビューで指摘されたFCW 0x89のI/O欄を追加測定した。空き桁が前後1桁にあると、GDSのIC、ピクセル入力、行・桁入力のどれでも欄頭を選び非表示となった。上キーは空き桁の列から移った。上下端とは独立に、左端側の欄頭1から左を押すとN−2、最終セルまでの欄から右を押すと2になった。Nは画面セル数。上下端の補足では `keyDown` が範囲外の位置を内部に持つ一方、行・桁経路の公開setterは画面端へ正規化した。両寸法・CCSID37と939の32件を独立JVMで繰り返し、`verification/acs-caret-edges.json` に記録した。欄の先読み順は `PS5250::processSelectionCursorInHiLightField` 、横の折り返しは `PS5250::processCursorMove` を直読した。
