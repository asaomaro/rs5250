# 検証結果 — TN5250継続欄の定義とホスト入出力

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各572件、失敗とignored 0。LinuxのClippyを通過した。両画面寸法で複数レコードの初期FFW継承、途中の標準欄、SBA再利用、不正区間・寸法・重複、未完と完了後のCFT/SOH/CUを確認した。追加3試験は実装前にUnsupportedFeature(FieldControl)で失敗し、実装後に通過した。既存の構造エラー用fixtureの0x8600を、同じロールバックを検証できる未対応0x8680へ変更した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各573件、失敗とignored 0。LinuxのClippyも通過した。176本の合成ワイヤを照合し、普通、GUI混成、開いた鎖、先頭だけのSBA、区間の最大返送長、DBCSの全件・変更、WCCと保持を確認した。実装前は継続READのUnsupportedFeatureで失敗した。最初の実装では最後のSI/SOを結合した全件READの空白が2バイト不足し、F6を読み直して修正後にすべて通過した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各574件、失敗とignored 0。LinuxのClippyも通過した。64本の合成ワイヤで、区間単位のSBCS、DBCSのSO/SIとNUL補完、空、最大幅、指定SBAと後続、0x10050141後の内容を確認した。未消費本文の拒否を外す変異で回帰試験が失敗し、復元後に通過した。
