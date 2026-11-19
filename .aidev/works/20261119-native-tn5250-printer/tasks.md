# タスク — TN5250プリンターセッション

## 実装方針

T1はGDSを純粋に扱い、T2で終了した帳票の復号結果を定義する。T3は直接接続上にこれらを結線し、T4でアプリが使う出力判断と結果の順序を確定する。T5でLinux・Windowsと手順を検証する。各タスクの回帰と独立点検の後にローカルへコミットする。

## 検証方針

ACSの二つの合成経路の記録と、接続・取消について元版が実機で得た順序を基準にする。単体fixtureで境界と情報露出、合成対向でTCP/TLS・部分送信・保留・EOF・停止、公開アプリ入口で古い権限と通知順を検証する。実機と印刷先は専用の識別子や許可された操作範囲が確認できた場合に用いる。Node.js、Java、実機を通常のRustビルドと試験へ要求しない。

## 作業項目

- [x] T1: プリンターのGDS開始・終了・通常応答、SCS/HPTの生ジョブ境界をpureに実装する
      対象: 新規 `crates/tn5250/src/printer/` の `core.rs`、`protocol/gds.rs::parse_record_core`、`telnet/startup.rs::parse_startup_response`。research F1〜F4/F9/F10、D1
      依存: なし
      AC: AC1, AC2, AC4
      検証: 固定診断位置と変動ヘッダー、I906/8902、開始前のデータ、0x40、sticky応答、空EOJ/CLEAR、exact 0x08、0x18、本文位置と収容上限を合成比較する
- [x] T2: SCSの途中末尾、HPTとCLEARを区別した公開用帳票データにする
      対象: `crates/scs/src/decoder.rs::Job::run` と `ScsDecoder`、新規 `crates/tn5250/src/printer/job.rs`、明示的なprinter依存。research F7/F11、D3
      依存: T1
      AC: AC2, AC4
      検証: 分割・不完全末尾、既存decodeの回帰、分離したSPCC寿命、HPTの非復号、Debugと容量
- [x] T3: 同じTCP/TLSとTelnetでプリンター用の宣言・認証・起動・終端を結ぶ
      対象: `crates/tn5250/src/printer/connection.rs`、`session/{transport,auth}.rs` の再利用、`terminal_type.rs` の printer declaration。research F1/F8/F9、architecture「所有と時系列」
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
      検証: 合成対向で宣言と応答順、同一接続の装置再候補、境界をまたいだ入力、確認つきTLSと期限、認証無し・合成provider、途中受信とEOF
- [x] T4: 公開セッションの出力判断、保留の受信、確認と停止を実装する
      対象: `crates/tn5250/src/printer/client.rs` と `crates/tn5250/tests/` の公開利用。D2、design「公開セッションと出力の判断」
      依存: T3
      AC: AC2, AC3, AC4, AC5
      検証: 受理前の停止、応答中断、確定と状態公開の順、保留中EOF、CLEAR/FF/CLEARの順、他接続トークン、競合判断、低速受信者と上限
- [ ] T5: 両OSの回帰と安全な接続確認、公開手順を記録する
      対象: `crates/tn5250/tests/`、必要に応じてアプリ境界の検証exampleと `scripts/`、`docs/reference/`。design「受け入れ基準との対応」
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5
      検証: LinuxとWindowsネイティブ、Node無しPATHの合成検証、成立条件の揃った実機観測、実機で未確認の範囲を記録
