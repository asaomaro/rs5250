# タスク — TN5250拡張グリッド罫線

## 実装順とテスト

WDSF境界を分離し、物理座標と保持量を持つ罫線を候補画面に追加する。保存・内部退避の境界を適用してから、通常セッションの公開画面で照合する。各作業をLinuxとWindowsネイティブMSVCで検査してローカルコミットする。

## タスク

- [x] T1: WDSFオーダーの全長と型を共通で切り出し、Unicodeを維持する
      対象: `crates/tn5250/src/datastream/{mod,structured,write,text}.rs` とWTD/Unicode試験
      依存: なし
      AC: AC1, AC4
      検証: 0x54の既存成功・失敗、0x5Fの7バイト全長、class/type・長さ不足、直後の文字オーダーを消費しないこと
- [x] T2: 罫線の物理的所有、形状の定義と消去、候補と予算を実装する
      対象: `crates/tn5250/src/datastream/{grid,structured,frame,limits,transaction,apply,mod}.rs` と `screen/{mod,grid}.rs` のモデル、候補の単体試験
      依存: T1
      AC: AC1, AC2, AC3, AC4
      検証: 0x60の短い形式と全minor、0x61、同寸と異寸、複数指示と部分消去、異常途中の公開前候補、保持・作業の上限
- [x] T3: 保存と内部退避の境界を明示し、公開画面に罫線をつなぐ
      対象: `crates/tn5250/src/datastream/{apply,control,error,frame,projection,transaction}.rs`、`datastream/input/sysreq.rs`、`screen/model.rs` と `datastream/grid/tests.rs`
      依存: T2
      AC: AC2, AC3, AC4
      検証: 旧payload・WEC・SysReqと罫線の共存防止、逆順での罫線受信の保留・拒否、全消去後の通常保存、公開画面を取った後の独立と計上
- [x] T4: ACSの結果を独立fixtureにし、同じ公開セッションで照合する
      対象: `crates/tn5250/tests/{display_grid,display_session}.rs`、このworkの検証証跡
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5
      検証: ACSの95/85/0セル、同寸クリア、境界共有の両軸と四隅、重ね塗り、直後の欄・Unicodeと公開セッションの再生
- [ ] T5: Node.js無しの両OS公開入口を確認し、使い方と未対応の境界を記録する
      対象: `crates/tn5250/examples/replay_session_probe.rs`、`docs/reference/native-tn5250-grid.md`、`docs/reference/native-tn5250-trace.md`、必要時のAGENTS.mdとaidev起動設定
      依存: T4
      AC: AC2, AC3, AC5
      検証: LinuxとWindowsの公開Rust入口で合成画面と罫線、Node.js無し、標準featureの回帰、再生と起動確認の同期
