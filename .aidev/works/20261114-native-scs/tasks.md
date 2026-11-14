# タスク: SCSのRust移植

## 実装方針
原版契約とACSの既知修正を保存してから、共通model/UTF16/予算、decoder、report、HTML、native検証へ接続する。単一libraryの同じmodelと試験を共有するためsubtaskへ割らずserialとする。各taskは必要な試験・独立点検・strict verify・local commitの成功後に次へ進む。

## 作業順序と依存関係
下記の依存を正典とする。lib/契約を共有するので並行taskは実装しない。同じtask内部の独立ファイルの調査/作業を委譲しても、state/tasks/commitはrootが行う。T8は自前製品差分を持たないtest工程の確認で、coding承認時には未チェックで残す。

## リスク / 留意点
- 原版SCSのdecodeをchunk APIへ変えない。spcc/decode/FFの状態差、signed/EOFの確定した意味を保つ
- paintには印字時のraw/基礎幅/倍率/起点/順序を持たせ、本文や上書き後rawから復元しない。透明本文・paint・旧glyphを二重描画しない
- 縦線増幅/marks/空行storageと累積counterを確保前に検査する。row/col上限でpaint末尾を切らない
- ACSの独占表現/実採取bin/実機本文/秘密を追跡しない。旧値と意図した修正後、JS専用観測を分ける
- native probeの成立もkey isTrusted/実checked/実layoutで確認し、DOM文字列だけで合格にしない

## テスト方針
2回の新規採取とroot再採取、src/dist指紋、全commands/byte分類/各EOF、job/FF状態、signed/codec/alias/未知、paint印字列/extent/limits、全report関数/UTF16/HTMLescape・初期値を確認。既知修正はACS根拠と独立期待値へ対応付ける。両OSのnativeでキー/focus/全font/reading/倍率/scroll extent/clipとprint CSSを検証する。変異を検出・復旧し、base/ebcdicを含むworkspaceとcompiled成果物をNodeなしで実行する。実機は既存spoolを2回read-only取得し、原版/新Rust/ACSを匿名化比較する。

## タスク
- [x] T1: 原版SCS・report・HTMLの合成契約を出所付きで保存する
      対象: 新規 `reference/scs-oracle/{generate,values}.mjs`、`contracts/scs/fixtures.json`、`contracts/scs/corrections.json`、workのACS/実機/描画証拠。参照: research A1〜A5,A7、design契約保存、D3〜D11
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T2: SCS crateと公開model・UTF16処理・共有予算を作る
      対象: root Cargo.toml/Cargo.lock、新規 `crates/scs/{Cargo.toml,src/lib.rs,src/model.rs,src/text.rs,src/budget.rs}`、既存 `crates/base/src/{lib,whitespace}.rs`。参照: research A4,A6、design API/limits、architecture model/budget
      依存: T1
      AC: AC2, AC5
- [x] T3: 全ジョブdecoder・原版本文とpaint履歴・既知修正を実装する
      対象: 新規 `crates/scs/src/decoder.rs`、既存src/lib.rs/model.rs/text.rs/budget.rs、新規 `crates/scs/tests/decoder_contracts.rs` と必要な `tests/support/`、新規 `examples/scs_decode_probe.rs`。参照: research A1,A5,A6、designジョブ/印字、D3,D4,D6〜D8,D10
      依存: T2
      AC: AC1, AC2, AC5
- [x] T4: report-lineのUTF16・桁・読み替えとpaint表示を実装する
      対象: 新規 `crates/scs/src/report_line.rs`、既存src/lib.rs/text.rs/model.rs、新規 `tests/report_contracts.rs` と必要tests/support。参照: research A2,A4,A6、design Pure report API/reading
      依存: T3
      AC: AC2, AC3, AC5
- [x] T5: 自己完結HTMLとCSS/SVG描画・検証用artifactを実装する
      対象: 新規 `crates/scs/src/spool_html.rs`、`crates/scs/assets/spool.css`、既存src/lib.rs/text.rs/budget.rs/model.rs/report_line.rs、新規 `tests/html_contracts.rs` と必要tests/support、`examples/scs_html_fixture.rs`。参照: research A3,A6、design HTML/操作、D5,D9,D11
      依存: T4
      AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4, AC-I5
- [x] T6: Nodeなしの両native HTML操作・描画probeを追加して実行する
      対象: 新規 `scripts/scs-html-native.py`、`scripts/scs-html-native.ps1`、必要な `scripts/scs-html-native-checks.ps1`、共有 `scripts/scs-html-native-probe.js`、`crates/scs/examples/scs_html_fixture.rs` の合成ケース選択、`.aidev/config.yml`。参照: research A8/F13,F14,F18、design検証/AC-I、既存native smokeの所有/回収方式
      依存: T5
      AC: AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
- [x] T6-1: SBCSのUnicode幅差で透明本文がscroll領域を広げる経路を閉じる
      対象: `crates/scs/assets/spool.css`、必要な `src/spool_html.rs`、`tests/html_contracts.rs`、`examples/scs_html_fixture.rs`、共有 `scripts/scs-html-native-probe.js` と両native wrapper/検査の必要な対応。参照: D26のCCSID37/B5×200実測、既存semantic/paintの単独描画設計
      依存: T6
      AC: AC2, AC4, AC5, AC-I4, AC-I5
- [x] T7: 公開範囲・修正差・再採取と親T9の進捗を同期する
      対象: 新規 `contracts/scs/README.md`、`docs/reference/scs-compatibility.md`、README.md、親 `20261114-rust-webview-migration/{tasks,decisions}.md`、必要な検証前提文書。参照: research A7,A8、design全範囲/未確認
      依存: T6-1
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
- [x] T7-1: 両native probeの実行ケース集合を共有し片側の確認漏れを防ぐ
      対象: scripts/scs-html-native.py / scs-html-native.ps1 / scs-html-native-probe.js / scs-html-native-checks.ps1、必要な共有case manifest、docs/reference/scs-compatibility.md。参照: cross round1、既存の各wrapper実行loopとshared JS initialize/summary
      依存: T7
      AC: AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
- [ ] T8: test工程で最終両OS・Nodeなし・実機比較を行う
      対象: workspace fmt/clippy/test/buildとexamples、compiled契約、両OS native smoke/HTML probe、既存spool read-only比較、work test-result.mdと親の検証進捗
      依存: T7-1
      AC: AC1, AC2, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
