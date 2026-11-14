# タスク: Rustサーバー基盤

## 実装方針
静的snapshotとHTTP・停止所有をserver crateへまとめ、動作を検証してからTauriへ接続する。最後にNode無しの実プロセス試験と説明を揃える。小～中規模の接続変更のためsubtaskへ分割しない。

## 作業順序と依存関係
下の `依存:` に従う。全タスクは直列で行う。

## リスク / 留意点
- 初期画面はAPI失敗時にも一部描画される。DOMとAPIの両方で検証する
- 同一プロセスのserverを子PIDとしてkillしない。終了はtask/runtimeの所有で検証する
- 静的資産は一時的な既存dist入力であり、全機能移植やVueビルドのNode排除とは区別する

## テスト方針
- Rust実HTTP試験: 正常API・MIME・HEAD・未知経路・POST拒否・encoded traversal・symlink・不足root・占有port・終了中の接続・shutdown冪等
- Python実プロセス: Nodeを呼ぶと失敗するPATHでstandaloneとTauriを起動し、空状態とAPIを確認、SIGTERM／window.close／不足rootの状況表示／起動中終了を確認
- fmt/clippy/workspace test。Node比較試験は新製品の検証として実行しない
- キー・ホイール・focusを変更しないことをレビューする。IME／印刷／他OSは親workの未確認項目を維持する

## タスク
- [x] T1: Rust server crateの静的snapshot・HTTP・所有runtime・引数parserとstandalone CLIを実装し、境界／停止をRustで検証する
      対象: `Cargo.toml`、`Cargo.lock`、`crates/server`（新規） / research A3,A5
      依存: なし
      AC: AC1, AC3, AC4, AC5, AC-I2
- [x] T2: TauriのNode依存をRust server libraryへ置換し、起動状況・origin制限・終了所有と初期DOM probeを接続する
      対象: `crates/desktop/Cargo.toml`、`crates/desktop/src/main.rs`、`crates/desktop/src/policy.rs`、`crates/server` の取消伝播 / research A1,A2,A4、T2 round1指摘
      依存: T1
      AC: AC2, AC3, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
- [x] T3: Node無しのnative smoke・起動説明と既存比較の分離を整え、実プロセス検証を実行する
      対象: `scripts/native-smoke.py`（新規）、`README.md`、`AGENTS.md`、`.aidev/config.yml`、`Cargo.toml`、`reference/node-prototype`（旧比較コードの隔離）、両binaryのmain（取消と診断の結線）、親workの進捗記録 / design対象範囲
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
