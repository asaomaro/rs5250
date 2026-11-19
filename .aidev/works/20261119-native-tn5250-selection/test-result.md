# 検証結果 — TN5250拡張選択欄

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各515件、失敗・ignored 0。Linuxの同対象Clippyも成功。公開選択肢の本文は物理セルに含まれる秘匿結果を参照し、内部のダミー・退役欄・オペランドをコピーしない。標準欄と付属の合算上限、公開カーソル参照、元の状態と候補の別予算、SysReqに取り込まない選択欄を確認した。私有選択欄の保持量を除く変異で回帰試験が失敗し、元に戻すと通過した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各520件、失敗・ignored 0。Linuxの同対象Clippyも成功した。選択肢・種別・付属、先行効果付きのsense、窓の型照合と選択欄の寿命を検証した。CCSID 37/939、24×80・27×132で右端の許容と否定応答を合成ACSのF17と照合した。Workingを0にした回帰で、共通件数を超過した命令がWorkingを消費する前に件数のエラーになることを確認した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各524件、失敗・ignored 0。Linuxの同対象Clippyも成功した。F9・F18のラベル・指示子・メニュー線・ボタン・付属バーと、SOH/CFT、D9/58、D9/5Fの物理面を比較した。合成DDS罫線とボタン枠が同じ位置にあっても、ホストの色・線種が維持される。非表示属性0x27を適用しない変異では公開本文の回帰が失敗し、元に戻すと通過した。

## T4

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各529件、失敗・ignored 0。LinuxのClippyも成功した。CCSID 37/939の各起点でF19の矢印を比較し、F20のホスト初期カーソル、標準欄と選択欄のTab、単一選択、画面版の拒否、施錠、F16のバーの端と量を検証した。選択肢指定の0xD9を既存の保留・READ送信経路で観測した。旧AID制限を戻す変異で回帰は失敗し、元へ戻すと通過。選択結果のREAD本体はT5で扱う。

## T5

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各533件、失敗・ignored 0。LinuxのClippyも成功した。F21の標準・選択・標準の順、付属バーの全欄READとMDT READ、F22のWCC変更欄解除を確認した。auto-enterは返信に載った欄だけを生成成功後に解除し、MDTと物理本文を維持する。選択状態の解除を省く変異で回帰試験が失敗し、元へ戻すと通過した。

## T6

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各539件、失敗・ignored 0。LinuxのClippyも成功した。N5SFの全件・部分復帰、混成READ順、領域外の本文、退役欄、上限の一致・1バイト不足、末尾の切断と不正値、保留中のホストAIDを確認した。F13と同じSBA・異なるSBAでSysReq中の復帰と解除を検証した。F23はCCSID 37/939の2起点でWECの重なりとネット復帰を照合した。保存した順序を無視する変異で回帰試験が失敗し、元へ戻すと通過した。

## T7

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各539件、失敗・ignored 0。LinuxのClippyも成功した。公開TCPセッションの合成相手で、版付き選択、古い画面版の拒否、標準欄・選択欄・標準欄のREAD応答と保存復帰を確認した。復帰の前後で同じREADバイトを得た。Node.jsをPATHから外した両OSの公開再生で、文字・罫線・窓・選択欄と復帰後の公開入力を確認した。数値と出力は `verification/t7-public-probe.json`。
