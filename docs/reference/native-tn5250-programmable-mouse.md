# TN5250のプログラマブルマウス

IBM i のD9/55が定義した操作を、版付きの `DisplaySession::submit` で送れます。画面から得た `DisplayVersion` と `Interaction::Input(InputAction::Pointer { .. })` を組み合わせます。行・桁は0から始まり、ボタンは左・右・中、操作は押下・クリック・ダブルクリックです。Shiftの状態を `shifted` に渡します。

左の無修飾クリックでは、スクロールバー、選択欄、FCW 0x8Aの欄を先に処理します。ホスト定義の二段階操作は、第一位置にマーカーを表示できます。第二操作が成立した時点で現在位置と第一位置を返信し、READが届いていなければ返答を保留します。全画面の復帰ではマーカーを表示し、保存された定義を使って新しい操作を受け付けます。部分復帰でも定義と欄属性を戻します。

ネイティブアプリがOSのダブルクリック間隔を取得した場合は `DisplayOptions::pointer_click_interval` に渡します。既定は500msです。単発の保留やロック中の受理は、操作の受付結果を返します。遅れてAIDを送った時点の画面と送信情報は `subscribe()` から取得できます。

## 検証

```sh
cargo test -p ts5250-tn5250 --features client,printer --test display_session --offline --locked
cargo build -p ts5250-tn5250 --features client,printer --example replay_session_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
```

WindowsはネイティブRustで同じCargoコマンドを使い、`target\debug\examples\replay_session_probe.exe --self-check` を実行します。公開TCPでは古い画面版の拒否、マーカー、保存・復帰、第一位置を含む返信、切断での取消を照合します。再生では、Node.jsのないPATHで復帰した画面に対する二段階入力とワイヤを照合します。

D9/70の拡張能力申告とTauriの実画面入力は移行台帳のT10-18で追跡しています。PUB400の専用DSMからD9/55を発行した結果とmacOS実機は未確認です。
