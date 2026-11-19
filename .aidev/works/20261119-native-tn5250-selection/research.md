# 調査 — TN5250拡張選択欄

## 調査の問い

- Q1: 型、マイナー、選択肢の位置と付属スクロールバーをACSがどう解釈するか。
- Q2: どの物理キー、状態、アドレスがREAD返信に入るか。標準FIELDとの関係は何か。
- Q3: 除去、形式のクリア、ネット保存、内部退避でどの状態が残るか。
- Q4: 実装上の所有、公開、候補の限度の境界はどこか。

## 判明した事実

- F1. ACS `ENPTUI5250.processWSFOrder` は現在SBAでD9/50を処理する。種別1は `ENPTUIMenuBar`、0x41/0x51は `ENPTUIPushButtons`、残りは `ENPTUIChoiceSelectionField` へ渡す。合成では1、11、12、21、22、31、32、41、51（16進）の3分類をCCSID 37/939、2起点で同じ結果として観測した。付属は親と別のFFT項目として追加する。
- F2. ACS `ENPTUISelectionField` は16バイトの主部を読み、flag2 0x80のとき総行数と位置を各4バイトで読み、マイナーへ進む。型1、0x11、0x12、0x41、0x51の付属は0x10050112。旧実機のWDSFBEH W2と今回の合成では、型0x21で総行300・位置16、DとEの本文、独立した付属構造、D9/58で両方の除去を確認した。
- F3. `ENPTUIChoiceText` はflag1の上位2ビットで可能・初期選択・不可能を決める。0x80と0xc0は選択不可。選択肢flag3の0x80を欠く本文は落とす。旧実機WDSFBEH W1および合成でA/B/CのBが消え、A・Cが詰まる。複数行で列数に届かない末尾は内部ダミーで埋まる。合成W1のSBA 329では物理起点 [329,338,347]。ダミーが選択・公開の対象となるかは入力経路で確認する。
- F4. 合成でRead MDTを受け取り、選択欄へカーソルを置き、Slash→Right→Slash→Enterを経由した。単一選択欄で二つ目を選ぶと一つ目が解除され、基準位置では公開カーソル332→340、返信のAIDはF1、SBAは05/0B、選択状態は0021だった。起点を変えた経路は576→584、SBAは08/0F、選択状態は同じ。CCSID 37/939で反復した。旧JSの `submitGuiSelection` は選択状態から鍵名を決めて `sendAid` を呼ぶ。今回のACSの選択状態がREAD本体へ入る経路をRust設計で扱う。
- F5. 同じ合成選択後、ACSのネットSAVE→CLEAR UNIT→RESTOREで、選択状態と範囲、カーソルが復帰した。二つの起点と両CCSIDで同じ結果を得た。D9/58はオペランド2バイトを受け付け、違う長さは0x10050110。ACS `removeGUISelectionField` は現在SBAと一致する最初の対象を処理し、ボタンの旧型の再描画にも分岐する。
- F6. 原典 `ENPTUISelectionField.processMinorStructures` の通常欄は0x10を長さ4以上、0x01を4〜19で読む。メニューバーの0x09は `ENPTUIMenuBar.processMinorStructures` に固有の制限がある。旧実機WDSFMINOR M01〜M05は0x10050113を観測した。完結したマイナーと未着のWTDの形を区別して実測結果を追加する。

- F7. ACS `ENPTUISelectionField.getSelectedChoices` は単一選択を2バイトで返し、未選択は0000、選択時の第2バイトは1始まりの番号+31。複数選択では各選択肢の0またはF1を並べる。auto-enter時の取り出し後に `selected` を解除する分岐がある。 `DS5250.sendAll` の全件とMDTの両分岐は選択欄とスクロールバーを特別扱いし、標準文字欄の末尾ヌルの扱いと区別する。F4で単一2番目の0021を照合済み。合成の複数選択では2択を選ぶとダミー末尾を含むF1F100、auto-enterでは最初のSlashが0020を送信してロックし、選択が解除された。37の基準と939の別起点で確認した。

- F8. ACS `clearENPTUIConstructs(false)` は窓だけを維持する。合成のSOHとCFT後の選択欄と付属構造は非現役のtype 0、CU・CUA・D9/5Fで内部一覧も空になった。D9/59の型が一致しない場合は窓・欄・付属が残り、一致した通常窓の除去では3つとも外れた。CCSID 37と939の別起点で反復した。部分保存とSysReqはF11で確認した。

- F9. ACS `ENPTUIChoiceSelectionField.draw` の選択マーカーは起点の2つ前に属性、1つ前にフォント値を置く。合成の単一未選択は0x164b、複数未選択は0x1440。種別0x41/0x51は幅を空白で埋め、付随する上辺・下辺と端を作る（`ENPTUIPushButtons.draw`）。合成ではSOHで5種のホスト文字が残った。ボタンの罫線はCCSID 37でSOH後も残り、D9/58で外れた。939ではSOH時点で外れた。両CCSIDをそれぞれ2起点で比較し、起点でなくCCSIDに対応する差を確認した。
- F10. `ENPTUI5250.getENPTUIFieldContents` は付属のとき選択結果の後ろにスクロール増分を付ける。合成の型0x21で2番目を選択したREAD MDTはSBAに続き002100000000を送信した。CCSID 37/939の別起点で一致した。非0増分と標準欄を混ぜた順序はF11・F12に記録した。

- F11. 先頭と後ろにMDTの標準欄を置いた合成では、返信SBAは行1の標準欄、行5または8の選択欄、行16の標準欄の順になった。行20だけを部分保存しCU後に復帰しても、選択欄の構造・選択状態・本文のC1C1C1は保存の物理領域外に復帰した。選択欄の再描画はACS `restorePS` にもある。その後のSysReq中も構造と選択状態は保たれ、解除ではカーソルだけが戻った。37と939の別起点で反復した。SysReq中の選択欄置換はF13で確認した。WECと暗転の組み合わせは実装検証で追加する。
- F12. W2の付属スクロールバーの上矢印は欄起点から16セル、下矢印は96セルの位置だった。ACS `setENPTUIScrollBarIncrements` を上矢印に実行した合成でAID F4、SBAに続く欄状態0000と増分00000001を観測した。CCSID 37と939の別起点で同じ。クリックの座標と別のAIDでの送信は、単なる0埋めの付属返信と区別できる。

- F13. 選択1・本文Aの旧画面をSysReqで退避し、選択2・本文Dのネット保存を復帰した。READ IMMEDIATEは復帰直後もSysReq解除後も選択2の0021を返した。保存した新しい欄を2行下へ移した別経路でも、解除後の返信SBAは新しい位置だった。解除は旧カーソルと旧物理本文Aを戻すが、新しい欄の構造とホストのREADの参照は巻き戻さない。CCSID 37と939で同じSBAと別SBAの計4経路を確認した。
- F14. ボタンをSOHで退役させて欄の位置を別の文字で上書きし、別領域を部分SAVE→CU→RESTOREした。ACSはボタンの構造を復帰せず、元の本文も再描画しなかった。CCSID 37と939の別起点で一致した。ACS `restorePS` が現役の種別2〜4にだけラベルを戻す挙動と一致する。
- F15. auto-enter有効、初期選択とMDTをホスト指定した選択欄で、キー操作を挟まずREAD IMMEDIATEを2回実行した。初回は0020を返して選択を解除し、2回目は同じ欄を0000として返した。初回の解除後もMDTは残った。CCSID 37と939の別起点で一致した。
- F16. 付属の8行バー・総行300で現在位置0、16、292を試験した。上端の上矢印と下端の下矢印はAIDを送らずMDTを立てない。許可された上下の矢印はF4/F5と量1、つまみ前後のページ位置は同方向のAIDと表示行数8を返した。直後のREAD IMMEDIATEでも同じ量が残った。CCSID 37と939の別起点で一致した。ドラッグは別の原典経路であり、独立スクロールバーと合わせる。

- F17. `ENPTUIChoiceSelectionField` の右端補正は、物理行の幅と別に境界値80を使う。長さ3の1択は24×80の78・79桁で物理文字が次行へ渡っても受理され、80桁は指示子付きのみ受理された。27×132の128桁で同じ本文が収まれば両方受理され、129〜132桁の切り詰めで0x10050112になった。ACSを各画面寸法に再初期化し、両CCSIDと2行を使って確認した。

## 実装アンカー

- `crates/tn5250/src/datastream/structured.rs::apply` が受信区間を所有し、`window.rs` に閉じたsense・候補・窓の寿命の実装例がある。
- `datastream/frame.rs::Frame`、`projection.rs`、`screen/model.rs::{Screen,PublicScreen}` が現役・予算・公開の境界になる。秘匿された本文を公開メタデータや派生Debugで再露出しない。
- `datastream/input/navigation.rs` は矢印と個別の窓制限、`datastream/reply.rs` 周辺は入力の返信とMDTを扱う。公開セッションの入力は `session/interaction.rs` と版付き `DisplaySession::submit` を通る。
- `datastream/saved.rs` と `saved/window.rs` が閉じたN5SF末尾の前例。WEC・SysReq・ネット保存を同じ寿命と仮定せず、それぞれ実測する。

## 根拠と未確認

原典は手元の `acsbundle.jar` に含まれる `plugins/emulator/acshod2.jar`。デコンパイルで確認した規則と、自作のGDSでローカルに呼び出した合成観測を記録した。合成のキー経路では実接続に代わり検証用Captureに現役FFTを束ねて実際の `PS5250.keyDown` を呼んだ。旧実機は元の作業 `20260928-wdsf-behaviour` と `20260928-wdsf-minor-sense`、および元の `scripts/host-src/dscmd.c` のWDSFBEH・WDSFMINORを参照。合成の各経路と入力応答は `verification/acs-selection.json` に記録した。本作業で専用DSMを再発行した実機値は未確認。
