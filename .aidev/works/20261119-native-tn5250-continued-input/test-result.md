# 検証結果 — TN5250継続欄の操作

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各580件が通過した。失敗とignoredは0。LinuxのClippyも通過した。新規回帰試験は、修正前にEndが先頭区間へ留まるため失敗し、修正後に昇順・逆SBA・未完の鎖、両画面寸法、物理矢印、Tab・BackTabを通過した。既存の縮約幅、窓とDBCSの移動試験も通過した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各583件が通過した。失敗とignoredは0。LinuxのClippyも通過した。最初の2試験は実装前に継続欄の編集が拒否されて失敗した。実装後にSBCSの連結挿入・Backspace・READ、逆SBAにおける情報保護、末尾の自動完了とAIDを確認した。F11の再SFは局所の符号位置と保護に対する打鍵・Deleteを確認した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各587件。失敗とignoredは0。LinuxのClippyを通過した。新規4件でOpenの上書き・挿入・削除、SO/SI・デッド桁、最終NULと空白、逆SBA、返送長の範囲外拒否、F12の次区間の保護とカーソルを確認した。最初の2件は継続欄の編集が対応前に拒否され、実装後に通過した。

## T4

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各590件が通過した。失敗とignoredは0。LinuxのClippyも通過した。修正前はOnly・Pure・Eitherの編集入口が拒否された。追加の三件でペアとガードを保つ区間編集、Onlyの自動AIDと退出待ち、Eitherの独立したモード切替、逆SBAでペアを失う場合の拒否を確認した。

## T5

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各594件が通過した。失敗とignoredは0。LinuxのClippyも通過した。実装前の2件は継続欄の消去と制御キーの入口で拒否された。実装後の追加4件で逆SBAを含むEOFとErase Input、Field Exit・Field−、SBCSとOnlyのDup、後続区間へのField Mark、短いEitherのガードとDBCSのHome桁を確認した。

## T6

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各594件が通過し、失敗とignoredは0件でした。LinuxのClippyも通過しました。両OSの公開TCPでCCSID 37・939、独立欄を挟む3区間への入力、古い世代の拒否、Enterの先頭SBAと連結した生バイト、施錠中の入力拒否、SAVE/CU/RESTORE後の同一READを検証しました。Node.jsなしの合成再生では保存・復帰後の版つきカーソル移動、打鍵、完全なAIDの返信、施錠解除、選択操作と正常なtrace終端を確認しました（verification/t6-public-probe.json）。
