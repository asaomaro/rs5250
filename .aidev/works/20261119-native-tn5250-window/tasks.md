# タスク — TN5250拡張窓

現役の窓モデル・公開と予算を作り、受信と物理描画、矢印、ネット保存の順で結線する。各タスクをLinuxとWindowsネイティブで検証し、独立点検の後にローカルコミットする。実装の全段階で拡張の申告は親の後続に残す。

- [x] T1: 物理位置・窓の公開型、現役一覧と予算を結線する
      対象: `crates/tn5250/src/screen/{mod,model,window}.rs` と `datastream/{mod,frame,projection,limits,transaction,window_tests}.rs`
      依存: なし
      AC: AC1, AC2, AC4
      検証: 既定と合成窓の幾何、右端跨ぎと0寸法、ラベル範囲、公開画面の所有、保持・実施・公開予算、空の標準データ
- [x] T2: WDSFの閉じた形式と窓一覧・解除・削除および画面の寿命を結線する
      対象: `datastream/{window,structured,write,apply,control,saved,error,mod,window_tests,text_tests}.rs`
      依存: T1
      AC: AC1, AC2, AC4
      検証: 現在SBA、既定・枠・ラベルマイナー、包含・順序・タイプ一致、CFT/CU/SOH/5FとD9/52・59、検証範囲とF11の正常プレフィックス・否定応答
- [x] T3: 窓の枠・属性・本文と罫線の消去を候補の物理面へ反映する
      対象: `datastream/window/paint.rs` と `datastream/{window,structured,window_tests}.rs`
      依存: T2
      AC: AC1, AC2, AC4
      検証: F10の物理位置・文字、装飾属性と通常CCSID、枠とラベル、非表示、右端跨ぎ、描画で覆う罫線、削除時の残る画面
- [x] T4: 矢印での窓制約と原典の位置補正を既存入力へ結線する
      対象: `datastream/input/navigation.rs` と `datastream/window_tests.rs`
      依存: T2, T3
      AC: AC1, AC3, AC4
      検証: F4とF12のシーケンス、四方向と境界、制約解除・現在参照の消失、窓外とホスト座標、保持と他の入力
- [x] T5: ネットワーク保存と復帰に窓一覧と現在参照を含める
      対象: `datastream/{saved.rs,saved/window.rs,apply.rs,error.rs,window_tests.rs}`
      依存: T3, T4
      AC: AC1, AC2, AC4
      検証: 全画面・部分・空・異寸、明示解除と対象なし、範囲外のラベル本文、途中末尾や容量、ローカル復帰とネット窓の寿命
- [x] T6: ACS合成と照合し、Node.jsなしの公開セッションから両OSで検証する
      対象: `crates/tn5250/tests/display_window.rs`、`examples/replay_session_probe.rs`、`docs/reference/native-tn5250-window.md`、AGENTS.mdと検証証跡
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5
      検証: WDSF→公開画面・入力→保存・復帰、先行効果と否定応答後の継続、Node.jsなし、旧実機と今回の合成の範囲
- [x] T7: 非表示枠の公開値を秘匿し、保存用の元の値を維持する
      対象: `screen/{model,window}.rs`、`datastream/{projection,window/paint,window_tests}.rs`
      依存: T3, T5, T6
      AC: AC2, AC4, AC5
      検証: 四種の非表示属性、CCSID 37/939、公開窓・Debug・N5SF往復、通常枠の維持
