# 事前調査 — TN5250通信診断と再生

## 調査の問い

公開診断を通信のどこで観測すれば表示・プリンターが同じ意味を持つか。実際のデータと独立した合成再生で、どの境界まで既存の呼び出し経路を通せるか。認証・TLS・終端の意味を変えずに診断できるか。

## 判明した事実

- F1: 参照元 `packages/tn5250/src/trace/trace.ts` では受信をバイト列として記録し、送信は既定でマスクできる。設定次第では送信実データも記録される。 `packages/tn5250/src/trace/replay.ts` は保存した受信を再生して送信を蓄積する。送信期待値と即時照合する契約はそこにない。参照元 `packages/server/src/session-manager.ts` の `traceRecordsEnabled` は別の受信レコード診断。旧ファイルと現在の要件は異なる。
- F2: 手元のIBM配布物の入れ子jarから展開された `com.ibm.eNetwork.ECL.Transport::send` は通常経路で出力APIを呼び、指定時はflushの後にデバッグ用の送信記録へ進む。切断への分岐は内部の成否フラグに従う。非WFのflush例外でも直前の書込の成功フラグが残り得るため、ACSの送信ログ全般をflush成功の証明としては扱えない。ACSのコード表現は取り込まない。生データを書き出さない診断は本製品の要件で、ACSのデバッグ形式との互換は扱わない。
- F3: Rust `session::transport::Transport` を表示 `Conversation` と `PrinterConversation` が一つずつ所有する。TCPとTLSの違いを内部streamが吸収する。 `TransportConfig` は接続ごとに再利用でき、既定操作の設定である。接続に属する観測をそこへ共有すると、同じ設定で同時に開いた接続が混ざる。
- F4: `Transport::read` は保留を中断して同じstreamを再開できる。 `Transport::write` はpoll時点でstreamを局所へ取り出し、flush成功まで戻さない。実際にwriteを始める前の期限・閉鎖と、送信中のIO・期限を `TransportDelivery` で区別する。write futureのdropもstreamを終了させる。dropした読み取りをEOFとみなす根拠はない。
- F5: 表示とプリンターのactorsがプロトコル異常、既定や操作ごとの期限、停止を決める。ネットワークだけではその理由を識別できず、単一の終了イベントを設計するにはどの層が終端を確定したかを定める必要がある。
- F6: 既存transport試験と会話試験は有界な `tokio::io::duplex`、プリンターの公開入口確認はIPv4ループバックを用いる。TCPの分割は書き込み境界に揃わない。任意の分割やwrite保留を決定的に入れるには、それを制御できる合成stream側で観測する必要がある。実際のTCP/TLSの確認は既存テストが所有する。

## 影響範囲

RustのTN5250診断と再生、共通transport、利用側の接続選択。画面内容、設定、認証型、SCSデコーダ、ホストサーバー認可、Tauri表示は診断のペイロードにしない。

## 実現性 / リスク

運用型に整数と固定列挙を持たせれば、ダンプやデバッグを経由した実データの保持を除ける。送信・受信のイベントを増やすとactorの動作やバッファ予算にも影響するため、明示的な容量、既定無効、同一接続での公開順序を確認する。再生に渡された合成バイトは通信入力として別に制限し、運用用の診断へ寄せない。

## 実装アンカー

`crates/tn5250/src/session/transport.rs::{Transport,TransportError,TransportConfig}`、`session/{client,conversation}.rs`、`printer/{client,connection}.rs`、`crates/tn5250/examples/printer_session_probe.rs`、各transport・sessionの既存テスト。

## designへの申し送り

成功flushとTCP配送済みの境界、未poll・中断・失敗の区別、TLSの生レコードと内側の読取数、終端の責務を明文化する。合成対向は明示的な送信検査と終了検査を持たせ、実機へ向かう接続設定を受け取らない。
