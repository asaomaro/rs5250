# 検証 — TN5250罫線付き画面の保存と復帰

## T1

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットは各35バイナリ・467件が成功しました。別々の二面、明示空、保持予算と候補の原子性、単独ローカル入力と次のホスト受信、保留テープ再開後の表示を確認しました。

ホストレコード完了時の再合成を外した変異で `an_independent_local_input_preserves_visible_grid_until_the_next_host_record` が失敗し、復元後に成功しました。

## T2

Linux・WindowsネイティブのTN5250 `client,printer` と全ターゲットは各35バイナリ・470件が成功しました。表示先が重なる上下・左右の辺、矩形消去直後とホスト完了の後、画面外に回り込まない最後の行と桁、0x60で置き場と可視面を消す条件を確認しました。

矩形で可視面を消す処理を外した変異では `visible_rectangle_removes_coincident_targets_before_the_source_is_recomposed` が失敗し、復元後に成功しました。

## T3

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットは各35バイナリ・478件が成功しました。LinuxのClippyも通過しました。置き場と可視面の往復、明示空、27行から24行への復帰、行をまたぐ部分領域の外側、末尾の長さ・重複・容量超過、不正復帰時のレコード全体の原子性を確認しました。

部分領域の外側を保持せずに可視面を組み立てる変異で `partial_restore_updates_flat_visible_region_even_when_crossing_a_row` が失敗し、復元後に成功しました。

## T4

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットは各35バイナリ・481件が成功しました。LinuxのClippyも通過しました。同一レコード中の先行罫線、初回の空行退避、ネット復帰後に行だけを戻すこと、続くWTDまたは同寸クリアの再合成、行の罫線を加えた保持上限超過の原子性を確認しました。

退避していた可視辺を復元しない変異で `wec_ack_after_network_restore_replaces_the_saved_row_only` が失敗し、元の実装では成功しました。

## T5

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットは各35バイナリ・487件が成功しました。LinuxのClippyも通過しました。局所のResetとEnter、ホストWTDの再開、内部ネット復帰とホスト側置き場の維持、27×132から24×80への可視プレフィックス、旧右端の固定、部分復帰で外側の通常辺も残ることを確認しました。

罫線付き27×132の保留テープでは、従来の32 MiB累積Workingで72文字を入力した後、73文字目が上限で拒否されました。既定を64 MiBにして130文字すべてとEnter応答の実データを照合しました。これは累積割当量の上限であり、保持上限は2 MiBです。

旧右端を固定しない変異で `sysreq_resize_recovers_flat_visible_positions_and_current_host_source` が失敗し、元の実装では成功しました。

## T6

LinuxとWindowsネイティブで公開 `display_grid` の5件が成功しました。ACSと同じ合成フレームの件数・ハッシュを、全画面・部分保存、WECの同一レコード、SysReqのReset・Enterで照合しました。両OSでNode.jsの無いPATHからスタンドアロンの `replay_session_probe --self-check` を起動し、保存応答、消去と復帰後の文字・罫線・色と線種を確認しました。

公開セッション再生から復帰命令だけを外した変異は失敗し、復元後は元のJSONで成功しました。
