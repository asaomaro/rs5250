# RustのIBM 3270接続と検証

`ts5250-tn3270` は基本TN3270と基本TN3270Eの表示端末を提供します。モデル2〜5と、EBCDIC・日本語DBCS、欄属性を扱います。Rustの `TerminalOptions` で機種、CCSID、汎用またはIBM iプロファイルを選びます。IBM iではプロファイルに基づいて環境を申告し、F1〜F12の第2段をホストの解錠後に送ります。

[公開クレートの入口](../../crates/tn3270/src/lib.rs)

| Rustの入口 | 用途 |
|---|---|
| `Session::receive` / `Session::view` | 完結したレコード、イベント順序、画面世代、秘匿済みのセルと欄 |
| `Session::type_text` / `Session::edit` | 入力と欄編集。途中失敗は適用済み文字数と理由を返します |
| `ConnectionConfig::prepare` / `Connection::connect` | `client` featureによるTCP、または明示したCAによるTLS |
| `Connection::poll` / `Connection::close` | イベント取得とローカル終了。終端エラーも先行確定イベントを返します |

TCP、TLS、Telnet交渉の開始には共通の絶対期限を使います。TLSは証明書の鎖・名前・有効期間を検査します。Keepaliveは `with_keepalive` を指定した場合に有効です。送信に着手した後の失敗や取消は送達不明で、同じ接続からの再送は行いません。

## LinuxまたはWSL

```sh
cargo build -p ts5250-tn3270 --features client --example tn3270_session_probe --offline --locked
cargo test -p ts5250-tn3270 --all-targets --offline --locked
cargo test -p ts5250-tn3270 --features client --all-targets --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/tn3270_session_probe --self-check
/usr/bin/python3 -I scripts/tests/test_tn3270_probe.py target/debug/examples/tn3270_session_probe
```

## Windowsネイティブ

Windows側のRustとMSVCを使います。`cargo` でWindows用の成果物を生成してから、同じ出力先のexeを指定します。

```powershell
cargo build -p ts5250-tn3270 --features client --example tn3270_session_probe --offline --locked
cargo test -p ts5250-tn3270 --all-targets --offline --locked
cargo test -p ts5250-tn3270 --features client --all-targets --offline --locked
py -3 -I scripts\tests\test_tn3270_probe.py .\target\debug\examples\tn3270_session_probe.exe
```

固定対向の自己検査は基本TN3270の平文と基本TN3270Eの検証付きTLSを起動し、Queryと入力の往復を確かめます。契約試験はコンパイル済みの同じ実行ファイルを空のPATHから起動し、余分な入力欄、重複キー、上限超過を接続前に拒否することも検査します。

## 指定したIBM iの初期画面

検証環境の `VERIFY_HOST` を使います。平文ポートは `--port` で指定でき、既定は23です。ログイン前の固定ラベル、物理属性桁数、表示可・非表示の入力欄、ローカル終了を照合します。

```sh
/usr/bin/python3 -I scripts/tn3270-live.py --binary target/debug/examples/tn3270_session_probe --repeat 2
```

```powershell
py -3 -I scripts\tn3270-live.py --binary .\target\debug\examples\tn3270_session_probe.exe --repeat 2
```

各回は空のPATHを持つ新規プロセスで、stdinへ `host`、`port`、`timeout_ms` の3項目だけを渡します。認証やホストのキー操作に進む入口はありません。レシートを保存する場合はJSONの判定項目と寸法だけを残します。

両OSの合成検査に加え、指定実機では匿名で初期画面までを検証します。新規実機でのTN3270E、TLS、日本語交換とGUIの操作感は関連する後工程に記録します。

[受け入れ基準と検証記録](../../.aidev/works/20261120-native-tn3270/tasks.md)
