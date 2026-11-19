# タスク — TN5250拡張選択欄

公開・予算、ホスト受信と物理描画、入力とREAD、保存と公開セッションの順に結線する。各タスクはWindowsネイティブとLinuxで検証し、独立点検後にローカルコミットする。

- [x] T1: 選択欄の現役モデルと秘匿済み公開型、保持と候補の予算を結線する
      対象: `screen/{mod,model,selection}.rs` と `datastream/{apply,selection,frame,limits,mod,projection,saved,transaction,window}.rs`
      依存: なし
      AC: AC2, AC4
      検証: 位置、範囲、現役順と現在参照、公開候補、ダミーの除外、標準欄との件数、保持とWorkingの独立上限
- [x] T2: D9/50とD9/58の閉じた主部・マイナー、各種配置、寿命を処理する
      対象: `datastream/{apply,control,error,selection,structured,window}.rs` と `selection/` 配下
      依存: T1
      AC: AC1, AC2, AC4
      検証: F1〜F3・F5・F6・F8、開始SBA、短い完成命令、付属、種別・件数、プレフィックスとsense、複数個の順と窓除去
- [x] T3: 選択肢の文字・属性・指標、メニューバーとボタンの罫線を物理面に描く
      対象: `datastream/{paint,projection,selection,structured,mod}.rs`、`datastream/{selection,window}/`、`screen/grid.rs`
      依存: T2
      AC: AC1, AC2, AC4
      検証: F3・F9、表示属性と非表示、色と罫線所有、SOHとD9/58のCCSID差、付属バーの物理範囲
- [x] T4: キーと版付き選択操作を既存の候補・入力ガードへ結線する
      対象: `datastream/input/{aid,dispatch,edit,gui,navigation}.rs`、`datastream/{apply,input,reply,selection,write}.rs`、`datastream/selection/`、`tests/display_session.rs`
      依存: T3
      AC: AC2, AC3, AC4
      検証: 選択可否、二種の選択、フォーカス・矢印・Tabと窓、Slash・Space・Enter・AID、古い画面版、付属のクリック位置
- [x] T5: 選択結果のREADとAID・MDT、付属スクロール量を扱う
      対象: `datastream/{control,field,frame,reply,saved,selection}.rs`、`datastream/reply/selection.rs`、関連する試験と欄の初期化
      依存: T4
      AC: AC1, AC3, AC4
      検証: F4・F7・F10〜F13・F15・F16、単一・複数・付属・混成READ、端の無作用、auto-enterと即時READ、失敗時の原子性
- [x] T6: 選択状態をN5SFと内部退避の所有境界に結線する
      対象: `datastream/{saved,apply,selection}.rs`、`datastream/saved/selection.rs`、`datastream/selection/{wire,paint}.rs`
      依存: T3, T5
      AC: AC2, AC3, AC4
      検証: F5・F11・F13・F14・F21・F23、選択末尾の閉じた形、部分範囲外の再描画、非現役、SysReq中・解除後のSBAとREAD、WEC
- [x] T7: 両OSの公開セッションでNode.jsなしの合成対向を検証する
      対象: `crates/tn5250/tests/`、`examples/replay_session_probe.rs`、`docs/reference/`、検証証跡
      依存: T6
      AC: AC1, AC2, AC3, AC4, AC5
      検証: D9/50→公開画面・入力→READ・保存復帰、別世代拒否、合成と旧実機の区別、両OSのNo Node

- [x] T8: メニューの区切りと複数行の宣言範囲を補正する
      対象: `datastream/selection/wire.rs`、`datastream/selection.rs` とF24の合成証跡
      依存: T2, T3, T7
      AC: AC1, AC2, AC4
      検証: 24×80と27×132の末尾、平面内の右端跨ぎ、senseと描画位置
- [ ] T9: Erase Inputで現役欄を解除してACSと同じREADとAIDを返す
      対象: `datastream/input/{dispatch,gui}.rs`、`datastream/selection.rs`、F25の合成証跡
      依存: T4, T5, T7, T8
      AC: AC1, AC3, AC4
      検証: 選択状態・再描画、MDTの保持、auto-enter AIDとHome前後のカーソル、両CCSID
