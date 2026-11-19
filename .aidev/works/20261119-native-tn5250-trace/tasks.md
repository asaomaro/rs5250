# タスク — TN5250通信診断と再生

## 実装順とテスト

診断データの境界を固定し、既存通信路へ組み込む。合成streamを独立して作り、表示・プリンターの会話と公開入口へ合流させる。WindowsネイティブMSVCとLinuxでタスクを確認し、最後にNode.js無しで両OSの公開入口と回帰を実行する。

## タスク

- [x] T1: 接続単位の固定診断型、開設の記録と有界な観測を作る
      対象: `crates/tn5250/src/session/{mod,trace,transport}.rs`、診断単体試験
      依存: なし
      AC: AC1, AC2
      検証: 既定無効の基盤、開設の成功・失敗、容量上限、欠落数、単調順序、飽和、別接続の分離、値に実データを保持しないこと
- [ ] T2: 共通transportの読み書きと終端を診断に接続する
      対象: `crates/tn5250/src/session/transport.rs` とtransport試験
      依存: T1
      AC: AC1, AC2, AC4
      検証: 合成streamとローカルTCP/TLSで、読取りの保留、未開始、write保留・取消、flush成功、終端と順序
- [ ] T3: 有界な入力、応答の照合と終了を持つ合成streamを作る
      対象: `crates/tn5250/src/session/{mod,replay,transport}.rs` と再生単体試験
      依存: T2
      AC: AC3, AC4
      検証: 分割、stepとbyteの総量、送信不一致、過剰な出力、write/flush保留、中断、期限、EOFとshutdown、結果の寿命
- [ ] T4: 表示・プリンターの通常会話と公開合成入口へ接続する
      対象: `crates/tn5250/src/session/{client,conversation}.rs`、`printer/{client,connection}.rs`、既存の公開入口テスト
      依存: T2, T3
      AC: AC1, AC2, AC3, AC4
      検証: 通常接続を維持し、診断の表示・プリンター間分離と、合成通信での状態・送信期待・終端とactorが待機したままの絶対期限を両者で確認
- [ ] T5: 両OSでNode.js無しの使い方と動作範囲を検証する
      対象: `docs/reference/native-tn5250-trace.md`、`crates/tn5250/examples/`、`AGENTS.md`、aidev起動設定と検証証跡
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5
      検証: Linux・Windowsの通常featureとclient/printer、Node.js無しPATH、公開合成入口のsmokeと機密の確認
