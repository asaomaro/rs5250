# TN5250通信診断と合成再生

Rustライブラリの `client` featureで表示セッションの通信診断と合成再生を使えます。プリンターを使うときは `printer` も指定します。

## 接続の診断

`session::trace::TraceCapture::new(128)` は、その接続だけで使う記録権と、別の処理にも渡せる読取側を返します。 `DisplaySession::connect_traced` または `PrinterSession::connect_traced` へ記録権を渡し、読取側の `snapshot()` で最新のイベントを読みます。通常の `connect` では記録を開始しません。宣言や出力ポリシーが接続前に拒否された場合は呼出結果で確認できます。

容量は1〜1,024イベントです。容量を超えると最も古いイベントを上書きし、`evicted` に欠落数を示します。順序は1始まりの番号、時刻は開始からの経過時間です。記録は接続の開始、読取長、書込予定長と結果、終了を持ちます。アドレス、装置名、認証、画面・帳票本文、通信バイトは記録項目に含みません。長さと通信時系列は運用情報として扱ってください。自動ログ出力とファイル保存はありません。

`Flushed` は期限内にローカルのstreamがflushを返したことを示します。相手が処理したかは5250の上位応答で確認します。送信前の期限切れは `NotSent`、途中IO失敗・途中取消は送信の可能性ありとして区別します。ホストからのEOF、ローカルshutdownの成功、所有者の破棄も区別します。上位セッションの終了理由は公開状態で確認できます。

## 合成再生

`session::replay::ReplayScript::new` に受信列、期待する送信列と終端を順番に指定します。 `DisplaySession::open_replay` と `PrinterSession::open_replay` は通常と同じ処理を使い、メモリー上のpeerと接続します。接続先の設定は不要です。

正常例の末尾は、相手からのEOFを示す `ReplayStep::Eof` か、アプリがshutdownを呼び出す `ReplayStep::Shutdown` です。異常例では書込・flushの保留、flush失敗を末尾に指定できます。送信はバイトの順序と内容を比較します。write呼出境界は任意に分割できます。受信と期待送信の合計は8 MiB、1,024ステップまでです。再生の制限時間は正の値から24時間まで指定できます。結果には位置・操作・原因だけが含まれます。運用用診断からの自動再生や旧形式の読み込みは用意していません。

## 実行

```sh
cargo build -p ts5250-tn5250 --features client,printer --example replay_session_probe --offline --locked
/usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
```

WindowsはネイティブのRustツールチェーンで同じCargoコマンドを実行し、`target\debug\examples\replay_session_probe.exe --self-check` を起動します。成功時は固定のJSONを1行返します。文字と罫線を含む表示画面、復帰した画面でのプログラマブルマウス操作、SCS帳票と応答、固定診断を合成入力で検証します。外部ホスト、ネットワーク用の接続先設定、Node.jsは不要です。
