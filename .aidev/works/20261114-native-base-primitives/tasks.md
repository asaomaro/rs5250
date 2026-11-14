# タスク: 共通語彙と純粋処理

## 実装方針
参照fixtureを先に確定し、Rustの小さな公開面を順に追加する。各タスクの検証・独立点検・ローカルコミットが成功してから次へ進む。小規模な単一libraryなのでsubtask化しない。

## 作業順序と依存関係
順序の正典は各タスクの `依存:` とする。実装ファイルとworkspaceの変更を共有するため直列で進める。

## リスク / 留意点
ECMAScript空白、UTF-16単位、CSV物理行、独立した幅表を一般的なcrateの挙動で上書きしない。通常のRust試験からNodeを起動しない。

## テスト方針
原版のcompiled関数から合成fixtureを採取し、Rustが独立に読み込む。Linux/Windowsのfmt/clippy/test、既存native smoke、実行時依存ゼロを確認する。macOSは未検証として残す。

## タスク
- [x] T1: 原版から合成契約fixtureと再採取手順を作る
      対象: 新規 `reference/base-oracle/generate.mjs`、`contracts/base/{fixtures.json,README.md}`。参照: research A1〜A5
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [x] T2: base crateと共通エラー・識別子を追加する
      対象: `Cargo.toml`、`Cargo.lock`、新規 `crates/base/{Cargo.toml,src/lib.rs,src/errors.rs,src/identifier.rs,src/whitespace.rs,tests/contracts.rs}`。参照: research A1,A2,A6
      依存: T1
      AC: AC1, AC2, AC6
- [x] T3: CSV解析と異常系の契約試験を追加する
      対象: 新規 `crates/base/src/csv.rs`、`crates/base/src/lib.rs`、`crates/base/tests/contracts.rs`。参照: research A3
      依存: T2
      AC: AC3, AC6
- [x] T4: SQL分割とUTF-16要約の契約試験を追加する
      対象: 新規 `crates/base/src/sql.rs`、`crates/base/src/lib.rs`、`crates/base/tests/contracts.rs`。参照: research A4
      依存: T3
      AC: AC4, AC6
- [x] T5: 独立した幅判定と境界の契約試験を追加する
      対象: 新規 `crates/base/src/width.rs`、`crates/base/src/lib.rs`、`crates/base/tests/contracts.rs`。参照: research A5
      依存: T4
      AC: AC5, AC6
- [x] T6: 利用手順と親workへ部分完了範囲を同期する
      対象: `README.md`、親 `20261114-rust-webview-migration/{tasks.md,decisions.md}`。参照: design 対象範囲、research 影響範囲
      依存: T5
      AC: AC6, AC7
- [x] T7: test工程でLinux/Windowsの全検証と既存起動確認を実施する
      対象: 既存 `scripts/windows-smoke*.ps1`、`aidev smoke`、workspace cargo fmt/clippy/test。本workの `test-result.md`
      依存: T6
      AC: AC7

T7は新しい製品差分を作らずtest工程で消化する。coding承認時点では未チェックを許す（decisions D2）。

- [x] T8: review指摘のCSV物理行カウンターを入力長と同じusizeにする
      対象: `crates/base/src/csv.rs::parse_csv`、根拠: review ラウンド1
      依存: T7
      AC: AC3
