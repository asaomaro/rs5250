# 検証結果 — TN5250スクロールバー

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各544件、失敗とignored 0。LinuxのClippyも成功した。独立バーの縦・横の物理セル、公開方向、つまみ、範囲、CCSID 37/939、24×80・27×132のフラット端とFFT仮欄、閉じたWDSFマイナー、標準・GUI欄の上限、公開snapshotの欄数を検証した。FFT仮欄の条件を除くと末端試験が失敗し、復元後に通過した。N5SFを有効にするT6までは独立バーを含む保存の入力を明示エラーにする。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各547件、失敗とignored 0。LinuxのClippyも成功した。D9/5BのSBA一致、付属の公開と専用READからの解除、親の量の保持を検証した。両CCSIDでD9/53とD9/50の双方向の包含、窓の内外、窓の右属性、SOH/CFT/D9/5F、消えたバーの物理セルを確認した。付属登録の検査を外す変異で回帰試験が失敗し、復元後に成功した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各549件、失敗とignored 0。LinuxのClippyも成功した。標準欄・独立バー・選択親・専用付属バーの全欄・変更READ、4バイトの負の量、定義順とSBAを照合した。独立と付属専用のMDTは全件解除と非バイパス解除を区別し、量は維持する。専用付属MDTの条件を外す変異で回帰試験が失敗し、復元後に成功した。

## T4

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各552件、失敗とignored 0。LinuxのClippyも成功した。F3の縦横、両矢印とページ、つまみ、端、0x40のカーソル移動有無、施錠と必須入力、版付き公開クリックを確認した。横方向はD9/DAを既存AID経路で処理した。左方向を縦AIDに戻す変異で回帰試験が失敗し、復元後に成功した。

## T5

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各554件、失敗とignored 0。LinuxのClippyも成功した。F4・F5・F10・F15の両方向、端、実位置の確認、無移動、連続ドラッグでの符号付き量、付属の専用MDTと親の独立、バーだけの描画を検証した。符号付き量を絶対値に置く変異で回帰試験が失敗し、元へ戻して成功した。

## T6

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各558件、失敗とignored 0。LinuxのClippyも成功した。負の量とつまみ、独立・選択・標準の混成順、付属の登録解除と専用MDT、SysReqの同SBAと移動、領域内の物理保存と領域外の再描画の違いを確認した。借用段階の短縮・不正値・保持上限を試験した。混成順の復帰を抜く変異で回帰試験が失敗し、元へ戻すと通過した。独立・付属の保存の一時ガードを解除した。

## T7

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各558件、失敗とignored 0。LinuxのClippyも成功した。公開TCPで版の拒否、クリック、連続ドラッグの正負量、N5SF復帰後の同じ4バイトを確認した。Node.jsをPATHから外した両OSの再生で罫線、窓、選択欄、独立横バーの復帰を確認した。結果はverification/t7-public-probe.json。
