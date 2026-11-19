# 検証結果 — TN5250拡張書き込みと能力申告

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各564件、失敗とignored 0。LinuxのClippyは成功した。37と939で非バイパス・バイパス、MDT、予約、制御バイト、先頭位置、負の応答と後続停止を確認した。宣言6・最大返送12の欄、負の最大返送長、両寸法の最終セルから先頭へのSBA進行を確認した。修正前は3つの回帰試験がUnsupportedFeature(Order)で失敗し、修正後は通過した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各567件、失敗とignored 0。LinuxのClippyも成功した。0xC0と対応する3つのCCSID、コード単位による容量、0x10050141/155、欄の内部、MDT、奇数本文の原子性を確認した。修正前はコード単位数と非対応CCSIDの回帰が失敗し、修正後は通過した。表示幅のガードを外す変異で明示Unicode欄の回帰が失敗し、ガードの復元後に通過した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各568件、失敗とignored 0。LinuxのClippyも成功した。ACSの16構成のD9/70のうちENPTUI無効の8構成を既存の値と照合し、ENPTUI有効の8構成が差分の4バイトを除いた完全なGDSで一致することを追加試験にした。既存D9/72の正・負を繰り返した。親T10-15〜18に申告のための機能を追記した。
