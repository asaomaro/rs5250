# タスク: base共有機能の残り

## 実装方針
原版pure契約を先に固定し、設定/フォント、診断/数値、共有loggerを検証可能な単位に分ける。各taskは試験・独立点検・strict verify・local commitの成功後に次へ進む。単一crateの共通機能でありsubtask化せず、loggerの寿命はarchitectureの不変条件に従う。

## 作業順序と依存関係
全てserial。lib.rs/契約試験を共有するので並行実装しない。T6は自前の製品差分を生まずtest工程で消化する。

## テスト方針
新規先への再採取byte一致、tagged非finite/UTF16のRust再生、設定値/エラー全文/候補全件、loggerの全level/enable/factory回数/live bindingsを照合する。Rust専用reentry/旧Drop/thread/panicは有限child probeで検証し、欠陥変異を検出して復旧する。旧base7とworkspace全体を両OSで検証し、NodeなしPATHと既存native smokeを通す。

## リスク / 留意点
factoryを取得時に固定しない。内部lockをcallback/旧値Dropへ持ち越さない。非finiteをnullへ、非整形式unitを置換へ丸めない。device aliasをcodec canonicalへ統合しない。アプリauditの所有をbaseへ移さない。

## タスク
- [x] T1: 出所付きの原版support契約を採取する
      対象: 新規 `reference/base-support-oracle/generate.mjs`、`contracts/base-support/fixtures.json`、workのACS数値証拠。参照: research A1〜A6/F1〜F12、design契約採取
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T2: 装置属性と証跡フォントのpure APIを追加する
      対象: 新規 `crates/base/src/{device_env,evidence_fonts}.rs`、既存 `crates/base/src/lib.rs`、新規 `crates/base/tests/support_contracts.rs`。参照: research A2,A5,A6、design Pure設定
      依存: T1
      AC: AC1, AC4, AC5
- [x] T3: TCP値検証とstr/UTF16のsocket説明を追加する
      対象: 新規 `crates/base/src/tcp_keepalive.rs`、既存 `crates/base/src/{errors,lib}.rs`、`tests/support_contracts.rs`。参照: research A3,A4,A6/F4,F5,F12、design数値/メッセージ
      依存: T2
      AC: AC2, AC5
- [x] T4: 共有logger・live任意bindings・raw messageと寿命を実装する
      対象: 新規 `crates/base/src/log.rs`、既存 `crates/base/src/lib.rs`、新規 `crates/base/tests/log_contracts.rs` と必要な `tests/support/log_probe.rs`。参照: research A1,A6/F7〜F12、architecture全体
      依存: T3
      AC: AC3, AC5
- [x] T5: 共有境界・再採取・親base進捗を同期する
      対象: 新規 `contracts/base-support/README.md`、`README.md`、必要な `docs/reference/base-support-compatibility.md`、親 `20261114-rust-webview-migration/{tasks,decisions}.md`。参照: design対象範囲/ドメイン、architecture tasks申し送り
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [ ] T6: test工程で両OSとNodeなし起動の最終検証を行う
      対象: workspace fmt/clippy/test/build、compiled契約、既存native smoke、work `test-result.md`、親の検証進捗記録
      依存: T5
      AC: AC6
