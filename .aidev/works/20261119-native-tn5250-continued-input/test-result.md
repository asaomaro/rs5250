# 検証結果 — TN5250継続欄の操作

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各580件が通過した。失敗とignoredは0。LinuxのClippyも通過した。新規回帰試験は、修正前にEndが先頭区間へ留まるため失敗し、修正後に昇順・逆SBA・未完の鎖、両画面寸法、物理矢印、Tab・BackTabを通過した。既存の縮約幅、窓とDBCSの移動試験も通過した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各583件が通過した。失敗とignoredは0。LinuxのClippyも通過した。最初の2試験は実装前に継続欄の編集が拒否されて失敗した。実装後にSBCSの連結挿入・Backspace・READ、逆SBAにおける情報保護、末尾の自動完了とAIDを確認した。F11の再SFは局所の符号位置と保護に対する打鍵・Deleteを確認した。
