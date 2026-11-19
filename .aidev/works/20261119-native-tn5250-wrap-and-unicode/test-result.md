# 検証結果 — TN5250の語送りと複合Unicode継続欄

## T1

両OSのTN5250 client・printer全ターゲットで各596件が通過し、失敗とignoredは0件。LinuxのClippyも通過した。新規の定義試験は着手前にFCW 0x8680がUnsupportedFeatureとなり失敗した。実装後は一行と複数行、単独と継続の競合FFW、FCWの順、子フラグの継承、同位置SFを確認した。全体・部分復帰と不正な欄フラグの拒否も通過した。既存の破損試験が使っていたbit 2はWrapに割り当てたため、未割当のbit 3に更新し、両OSで再実行した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各599件。失敗とignoredは0件。LinuxのClippyも通過した。新規の公開入力試験は導入前の生バイトに語送りのNULが無く失敗した。導入後は両寸法の打鍵・挿入・Delete・Backspace・Erase EOF、長語と連続する空白、DBCS Openの行末、候補があふれたときに受理済み入力と隣の欄を保つことを確認した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各602件。失敗とignoredは0件。LinuxのClippyも通過した。導入前は継続欄の打鍵とD9/54の本文に語送りのNULが無く失敗した。導入後は両寸法で通常・逆SBAの登録順、独立欄、Open DBCSのSO/SI・ペア、単独と子SBAへのD9/54、カーソルとMDT、次のWTDを確認した。
