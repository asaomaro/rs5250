# 検証 — TN5250の画面印刷と拡張画面制御

## T1

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各654件、LinuxのClippyが通過した。追加5件で行0、内部行、132桁の符号なし罫線長、右端、NLS、選択ボタン・ポインターとDDS罫線の重なり、返信の予算超過によるロールバックを確認した。実装前はマーカーとNLSがある行のどちらの回帰でも罫線長が0だった。

## T2

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各656件、LinuxのClippyが通過した。合成GDSの0x22で、両寸法のSOH指定行と最終行、先行IC、直後の0x62、ACK・Reset後の物理桁、逆順桁の拒否をF5と照合した。追加2件はいずれも既存処理で通過した。

## T3

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各658件、LinuxのClippyが通過した。追加2件でホストIC・MC、ローカルのTabと位置指定、継続欄の両段、実効属性の画面READ、元の属性への復帰と非表示欄のマスクを確認した。導入前はFCW 0x89がUnsupportedFeatureだった。中間実装では既存の9606 Work境界で通常描画が失敗した。既存の欄検査内で強調宣言を検出し、強調欄の無い画面の検査を元の費用に戻した。

## T4

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各661件、公開入口のdisplay_session_probe各3件、LinuxのClippyが通過した。追加3件でI/O強調欄の非表示、上下の入口座標、左右の欄境界、継続欄の頭と入口、WECのICとResetをまたぐ強調と移動を確認した。導入前はホストとローカル移動の両方が生の入口座標を公開した。F13のACS追加28件を独立実行で照合した。
