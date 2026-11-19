# 検証 — TN5250通信診断と再生

## T1

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットを実行し、各OSで33バイナリ・436件、失敗とignoredは0件でした。容量0・上限超過の拒否、最古イベントの欠落、sequence飽和、接続と読取側の分離、開設成功と期限超過を確認しました。

## T2

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各33バイナリ・437件が成功しました。合成の制限付きstreamで部分writeの期限・取消、期限切れの未送信、二重終端の防止を確認しました。TCPでは受信待機の取消と未pollのwriteで診断が増えず、受信、flush、EOFが順に現れました。TLSの正常終了と信頼・名前の拒否でも固定情報だけを取得しました。

取消の書込結果だけを外した変異では `partial_write_timeout_and_future_drop_dispose_the_stream` が失敗し、復元後に成功しました。

## T3

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各33バイナリ・443件が成功しました。Linuxの同構成のClippyも成功しました。分割入力、異なるwrite境界、期待との差・過剰送信、実行前の容量検査、EOFと明示shutdown、途中writeとflushの保留、flush失敗、I/Oが進まない間の合成期限を確認しました。

## T4

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各33バイナリ・448件が成功しました。公開のTCP接続と合成再生で、画面のセル・欄・ナビゲーションとプリンターのSCSバイト・帳票ページ・完了状態を照合しました。接続単位で診断が独立し、プリンターではホスト側EOF、表示では呼出側shutdownを検証しました。認証providerが通信路をpollせず待機している場合、画面入力待ち、プリンターの出力判断待ちを独立の再生期限で終了しました。

表示の再生監視を外した変異では `replay_deadline_interrupts_an_auth_provider_without_transport_polling` が失敗しました。実装の復元後に成功を再確認しました。

## T5

LinuxとWindowsネイティブMSVCで `replay_session_probe` をoffline・lockedでビルドし、Node.js系ツールのないPATHで実行しました。固定応答は両OSで一致し、合成画面、SCS帳票とflush、診断の終端を確認しました。証跡は `verification/t5-replay.json` です。
