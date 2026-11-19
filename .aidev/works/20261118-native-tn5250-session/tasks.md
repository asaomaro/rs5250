# タスク — TN5250表示セッションとネットワーク接続

## 実装方針

純粋な応答と時系列、実ソケット、単一会話、公開の入口を順に組み合わせる。T1でACS能力値と負返信、T2で既存ownerの状態通知、T3〜T5で両方向の会話、T6でアプリの入口、T7でネイティブと実機を検証する。保存設定、HTTP/MCP、Tauriの端末ビュー、プリンターやトレースを同時に変更しない。

## 依存関係と検証

各タスクは独立点検とローカルコミットの後に進める。既存純粋試験と両OSのRust行列を保持し、実I/O用featureを追加する。正常と不正の合成TCP/TLS、境界・故障・取消を同じライブラリー入口から検査する。検証用の合成証明書と相手をテストが所有する。Node.js、Java、ACSと実機は通常テストから分離し、合成証跡と実ホストの検証を取り違えない。実機の実証では固定済みの環境providerを用い、本文・資格情報・生通信を保存しない。

## タスク

- [x] T1: ACSの能力返信を生成し、D9/72の特定の負返信とレコード残りの打ち切りをpure処理に加える
      対象: `crates/tn5250/src/datastream/{apply,effects,query_reply,saved}.rs`、`tests/{display_saved,session_query}.rs`、`tests/data/session-query-replies.txt` — research F4/F8/F9、design「照会と認証」
      依存: なし
      AC: AC1, AC3, AC4
- [x] T2: Telnetモード変更をbatch順に渡し、READ待機AIDの発生・書込対象・消滅をpure ownerから識別できるようにする
      対象: `crates/tn5250/src/telnet/engine.rs`、`datastream/{input,apply,effects,reply}.rs` — research F5、design「表示への適用と送信の順序」、D1
      依存: T1
      AC: AC1, AC3, AC4
- [x] T3: 両クライアントで使う有界DNSの共有と、表示用TCP/TLSの設定・期限・取消・結果を構築する
      対象: `crates/base/src/` の明示feature、`crates/hostserver/src/client/dns.rs`、新規 `crates/tn5250/src/session/` の接続設定と通信路、関係する `Cargo.toml` — research F1/F6、architecture「所有と依存関係」
      依存: なし
      AC: AC2, AC4, AC5
- [x] T4: 起動確認と認証のprovided経路、通常レコードとNVT、純粋な表示および応答を会話に結線する
      対象: 新規 `crates/tn5250/src/session/` の会話・認証と `telnet/options.rs` の入力境界 — research F1〜F5、architecture「タスク間の契約」
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4
- [x] T5: 一つの接続で入力と受信を順序づけ、画面世代、有界保留、部分送信、連続READ、停止を処理する
      対象: `crates/tn5250/src/session/` の稼働ownerと内部I/O回帰 — research F5、design「表示への適用と送信の順序」、D1
      依存: T4
      AC: AC2, AC3, AC4
- [x] T6: 端末利用側の公開Rust入口、最新状態、入力と送信結果、終端の型を公開ルートから実証する
      対象: `crates/tn5250/src/session/` の公開入口、`lib.rs`、`crates/tn5250/tests/` の合成接続 — architecture「実行と公開の境界」
      依存: T5
      AC: AC2, AC3, AC4, AC5
- [x] T7: LinuxとWindowsネイティブでRust版の表示・標準入力・終了を確認し、次の入口向けの操作を文書化する
      対象: `crates/server/examples/display_session_probe.rs` の検証入口、`scripts/` の実行・試験、`docs/reference/` の表示セッション手順 — research F7〜F9、design「受け入れ基準との対応」
      依存: T6
      AC: AC1, AC2, AC3, AC4, AC5
