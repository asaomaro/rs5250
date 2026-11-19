# 検証 — TN5250拡張グリッド罫線

## T1

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットを実行し、各34バイナリ・450件、失敗とignoredは0件でした。WDSF宣言長の境界、0x54の既存入力、D9/5Fの直後に置いた文字、異常な構造後の以前の画面を確認しました。D9/5Fの直後の文字を検査する試験は変更前に `InvalidOrder` で失敗し、分離後に成功しました。

## T2

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各34バイナリ・456件が成功しました。八つのminor、短い構造、色と線種、矩形と個別消去、同寸のクリアとサイズ変更、先行命令や先行minorを破棄する異常系、保持と作業の上限を確認しました。

サイズ変更時の罫線破棄を外した変異で `gui_removal_and_same_size_clear_preserve_grid_but_resize_releases_ownership` が失敗し、復元後に成功しました。

## T3

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各34バイナリ・460件が成功しました。公開画面の罫線の所有と作業予算、通常保存と復帰、メッセージ行の両順の拒否、SysReqの退避中に受けた描画が復帰後に適用されることを確認しました。罫線をすべて消した後で、旧来のnative保存と復帰を完了できました。

候補の内部退避と罫線の共存検査を外した変異では `message_row_saves_cannot_mix_with_a_grid_in_either_order` が失敗し、復元後に成功しました。

## T4

Linux・WindowsネイティブのTN5250 `client,printer` と全ターゲットは各35バイナリ・464件が成功しました。LinuxのClippyも通過しました。公開画面の罫線をACSの可視面の位置へ投影し、CCSID939で95・85・同寸と異寸を照合しました。隣接する辺の上下・左右で2つの色と線種、片側のminor消去・矩形消去、同寸クリア、最後の四隅を試しました。ACSの左右の独立再測定はF9と `verification/acs-grid.json` に記録しました。

公開表示セッションで罫線、UnicodeのA、入力欄を同じ画面に表示しました。SysReqを選んだときは専用理由で拒否し、セッションを維持してローカル終了しました。

## T5

LinuxとWindowsネイティブで `--no-default-features --all-targets` は各33バイナリ・398件が成功しました。Node.js無しPATHで公開 `replay_session_probe` を実行し、合成画面の文字・罫線・色・線種が揃うことを確認しました。プリンターと通信診断も同じ起動で確認できました。証跡は `verification/t5-public-probe.json` です。
