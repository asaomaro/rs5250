# タスク — 新規利用者向けの設定・秘密・状態保存

## 実装方針

設定・個人状態・秘密を同じ保存サービスが所有し、共通の認可と書き込み手順を使う。各段階に独立した回帰を置き、公開入口と起動時の結線を一つのworkで検証する。実装と検証範囲を同じ保存所有者の変更として扱うため、別workへ分割しない。

## 依存と留意点

下記の依存に沿って、型と認可をファイルに結び、保存枠の上に秘密と個人状態を追加する。鍵を外部から持ち込む点、認可済みの型を生成する点、置換成功後に同期が未確認となる点を各境界に残す。各タスクは独立点検、aidev strict確認、ローカルコミットを済ませてから次へ進む。

## テスト方針

LinuxとWindowsのネイティブビルドで、合成入力と各OSの一時ディレクトリーを使う。公開APIから3役割と設定参照、入出力上限、競合、破損、失敗後の旧状態と再起動、鍵と暗号文の異常、秘密の非公開を検証する。意図した失敗を注入し違反の発生を確かめ、Linuxのaidev smokeとWindowsの起動検証を行う。通常回帰はNode.jsとホスト接続を必要としない。

## タスク

- [x] T1: 認証モード、アクター、スコープ、ID、通信方式、接続・セッションの検証済み入力を実装する
      対象: 新規 `crates/server/src/settings/{access,model,mod}.rs`、`crates/server/src/lib.rs` — research F1/A1、architecture「モデルと所有」
      依存: なし
      AC: AC1, AC2
- [x] T2: ローカルディレクトリーの所有、ロック、上限付き検証、スナップショットの置換と失敗結果を設定ストアの入口へ結線する
      対象: 新規 `crates/server/src/settings/disk.rs`、`settings/{model,mod}.rs` — research F4/F5/F7、architecture「更新の流れ」
      依存: T1
      AC: AC1, AC2, AC4
- [x] T3: 共有の信頼設定と資格情報、明示環境参照、鍵・AAD・暗号文・鍵照合を認可付きの保存と公開へ結線する
      対象: 新規 `crates/server/src/settings/secret.rs`、`settings/{model,mod}.rs` — research F1/F2/F6、design「認可と秘密」
      依存: T2
      AC: AC2, AC3, AC4
- [x] T4: 表示設定とマクロの所有、登録・更新・削除、公開値と明示解決を同じ保存の境界へ結線する
      対象: `crates/server/src/settings/{model,mod,secret}.rs` — research F1/F6、design「所有・表現」
      依存: T2, T3
      AC: AC1, AC2, AC3, AC4
- [x] T5: 単独サーバーとTauriの明示保存先、キーの任意入力、停止時のロック寿命を共通起動に組み込む
      対象: `crates/server/src/{arguments,lib,main}.rs`、`crates/desktop/src/main.rs` — research F3/A2、design「ディスクと起動」
      依存: T4
      AC: AC1, AC4, AC5
- [x] T6: 両OSの実行入口、公開手順、通常smoke、T13に引き継ぐ契約と制約を揃える
      対象: `README.md`、新規 `docs/reference/native-settings-state.md`、`.aidev/config.yml`、`scripts/native-smoke.py`、`scripts/windows-smoke.ps1` — research A2/A4、design「受け入れ基準との対応」
      依存: T5
      AC: AC1, AC4, AC5
- [x] T7: Windowsの正式Clippyで検出したディレクトリー作成のOS差を修正する
      対象: `crates/server/src/settings/disk.rs` — 正式ラウンド1の失敗の証跡、research F4/F5
      依存: T2, T6
      AC: AC1, AC5
- [x] T8: Linuxの保存ロックを所有者の停止時に明示解除し、記述子が複製された状態で回帰を確認する
      対象: `crates/server/src/settings/disk.rs`、`crates/server/tests/server.rs` — 正式ラウンド2の失敗、design「ディスクと起動」
      依存: T7
      AC: AC1, AC4, AC5
