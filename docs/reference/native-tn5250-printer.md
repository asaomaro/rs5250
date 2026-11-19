# TN5250プリンターセッション

`ts5250-tn5250` の `client,printer` featureで、プリンター用のTCP/TLS接続をRustアプリから利用できます。`PrinterOptions` にCCSID、必要なら装置名、ホスト側変換の機種、容量を渡します。`PrinterSession::connect` で接続し、`subscribe()` で開始・出力待ち・終了を観測し、`next_job()` で帳票を受け取ります。

- `PrinterContent::Scs` は元のバイト列と論理ページを持ちます。`PrinterContent::HostTransformed` は機種向けのバイト列を渡します。
- `PrinterJobEnd::Cleared` は受信途中でCLEARにより閉じた帳票を示します。SCS末尾が途中ならその状態を持ちます。通常EOJで途中末尾を検出した場合は終了し、最終応答を送信しません。
- `PrinterOutputPolicy::Capture` は帳票の公開枠を確保し、応答をflushしてから帳票を渡します。`Confirm` はEOJを保留し、利用側が出力を確認して `submit_decision` に `Written` または `Cancel` を渡します。`Cancel` も保留元の応答を送り、後から届いたレコードの処理を再開します。CLEARは出力判断を待ちません。
- `PrinterDecisionOutcome` は受理した判断とローカルの応答送信結果を別に示します。帳票IDは同じ会話で使う番号です。ホストの実際の印刷、取消、出力キュー上の状態は別途確認します。

## 検証コマンド

```sh
cargo build -p ts5250-tn5250 --features client,printer --example printer_session_probe --offline --locked
cargo test -p ts5250-scs -p ts5250-tn5250 --features ts5250-tn5250/client,ts5250-tn5250/printer --all-targets --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/printer_session_probe --self-check
```

WindowsではWindowsネイティブのRustツールチェーンで同じCargoコマンドを使い、`target\debug\examples\printer_session_probe.exe --self-check` を実行します。`--self-check` はループバック上で相手を作り、合成ジョブと最終応答、接続のローカル終了を確認します。

合成TCP/TLS、ACSの合成GDS、既存SCS試験でプロトコルを検証します。現在の検証環境では、実機で使用できる専用のプリンター装置と帳票が前提未成立です。実機での帳票受信・物理印刷・OSの印刷画面は未確認です。
