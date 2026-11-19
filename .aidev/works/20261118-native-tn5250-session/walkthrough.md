# 確認手順

1. `docs/reference/native-tn5250-session.md` のCargoコマンドで接続ライブラリーと検証exampleを作ります。LinuxとWindowsネイティブのそれぞれで `display_session_probe --self-check` を実行できます。
2. 合成テストでは `crates/tn5250/tests/display_session.rs` の最新画面・入力・終了、`session/conversation/tests.rs` の待機AIDと部分Telnet、`session/transport/tests.rs` のTCP/TLSを確認できます。
3. 許可された実機の匿名検証は資格情報を渡さず、英語のサインオン欄とローカル終了を確認します。起動時認証の検証はホストのパスワードレベルを明示し、固定の結果でメインメニューとサインオフ後の状態を判定します。

`verification/t7-native-live.json` は初期試行も含みます。LinuxとWindowsネイティブの正式な回帰は `test-result.md` を参照してください。
