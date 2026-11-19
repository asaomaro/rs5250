# タスク — TN5250罫線付き画面の保存と復帰

## 実装順

可視面の所有と適用結果を分離し、GDSとローカル操作の境界を固定する。既存Rust保存の領域と借用検証を拡張し、メッセージ行とSysReqを段階的に結線する。各タスクをLinuxとWindowsネイティブで確認してローカルコミットする。

## タスク

- [x] T1: 罫線の置き場と現在の可視面を個別に所有し、完了したホスト受信で再合成する
      対象: `crates/tn5250/src/datastream/{frame,apply,grid,projection}.rs` と罫線の候補・予算の単体テスト
      依存: なし
      AC: AC1, AC3, AC4
      検証: 同寸・異寸、明示空、候補複製と上限、完了受信と単独ローカル、保留テープの完了
- [x] T2: セル所有の辺を表示先で選択できるようにし、D9/60・61を両方の面で処理する
      対象: `crates/tn5250/src/screen/grid.rs`、`datastream/{grid,frame}.rs`、`datastream/grid/tests.rs`
      依存: T1
      AC: AC1, AC2, AC3, AC4
      検証: 片側の辺と矩形、開始・終了側のクリア、表示先で選んだ辺が異なる側も失わないこと、予算と候補
- [x] T3: N5SFに置き場と可視面の末尾を追加し、全画面・部分復帰に結線する
      対象: `crates/tn5250/src/datastream/{saved,apply,frame}.rs`、`datastream/{saved/grid.rs,saved/grid/tests.rs,grid/tests.rs}`、`crates/tn5250/src/screen/grid.rs`
      依存: T2
      AC: AC1, AC2, AC4
      検証: 両末尾、明示空と標準、同寸・異寸、部分可視面外を保持、跨る既存flat、長さ・順・重複・範囲・予算
- [x] T4: メッセージ行の退避と解除で可視辺を保持する
      対象: `crates/tn5250/src/datastream/{control,transaction,frame}.rs`、`datastream/{grid/tests.rs,saved/grid.rs}`、`crates/tn5250/src/screen/grid.rs`
      依存: T2, T3
      AC: AC2, AC3, AC4
      検証: WECの状態、同一レコード先行WTD、内部のネット復帰、元の範囲だけ変更し次のホスト入力で再合成
- [x] T5: SysReqの一時面と解除を結線し、受信再開を維持する
      対象: `crates/tn5250/src/datastream/{input/sysreq.rs,frame.rs,transaction.rs,control.rs,error.rs,limits.rs,grid/tests.rs,saved/grid.rs,saved/grid/tests.rs}`、`src/screen/grid.rs`、`tests/{display_foundation,display_session}.rs`、表示の参照文書
      依存: T3, T4
      AC: AC1, AC2, AC3, AC4
      検証: 入力範囲の可視辺、Reset・Enter、単独解除と保留再開、ネット復帰の入れ子、現在と退避の予算
- [ ] T6: ACS測定に対応する公開入口を両OSで検証し、利用方法を記録する
      対象: `crates/tn5250/tests/display_grid_snapshot.rs`、`examples/replay_session_probe.rs`、`docs/reference/native-tn5250-grid.md`、必要に応じたAGENTS.md・起動準備と検証証跡
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5
      検証: 数値を揃えたACSの再生、文字と罫線、公開セッションの往復、Node.js無し、両OSで現在の範囲を確認
