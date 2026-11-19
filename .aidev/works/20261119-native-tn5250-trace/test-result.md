# 検証 — TN5250通信診断と再生

## T1

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットを実行し、各OSで33バイナリ・436件、失敗とignoredは0件でした。容量0・上限超過の拒否、最古イベントの欠落、sequence飽和、接続と読取側の分離、開設成功と期限超過を確認しました。

## T2

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各33バイナリ・437件が成功しました。合成の制限付きstreamで部分writeの期限・取消、期限切れの未送信、二重終端の防止を確認しました。TCPでは受信待機の取消と未pollのwriteで診断が増えず、受信、flush、EOFが順に現れました。TLSの正常終了と信頼・名前の拒否でも固定情報だけを取得しました。

取消の書込結果だけを外した変異では `partial_write_timeout_and_future_drop_dispose_the_stream` が失敗し、復元後に成功しました。

## T3

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各33バイナリ・443件が成功しました。Linuxの同構成のClippyも成功しました。分割入力、異なるwrite境界、期待との差・過剰送信、実行前の容量検査、EOFと明示shutdown、途中writeとflushの保留、flush失敗、I/Oが進まない間の合成期限を確認しました。
