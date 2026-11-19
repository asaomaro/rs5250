# 検証結果 — TN5250の語送りと複合Unicode継続欄

## T1

両OSのTN5250 client・printer全ターゲットで各596件が通過し、失敗とignoredは0件。LinuxのClippyも通過した。新規の定義試験は着手前にFCW 0x8680がUnsupportedFeatureとなり失敗した。実装後は一行と複数行、単独と継続の競合FFW、FCWの順、子フラグの継承、同位置SFを確認した。全体・部分復帰と不正な欄フラグの拒否も通過した。既存の破損試験が使っていたbit 2はWrapに割り当てたため、未割当のbit 3に更新し、両OSで再実行した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各599件。失敗とignoredは0件。LinuxのClippyも通過した。新規の公開入力試験は導入前の生バイトに語送りのNULが無く失敗した。導入後は両寸法の打鍵・挿入・Delete・Backspace・Erase EOF、長語と連続する空白、DBCS Openの行末、候補があふれたときに受理済み入力と隣の欄を保つことを確認した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各602件。失敗とignoredは0件。LinuxのClippyも通過した。導入前は継続欄の打鍵とD9/54の本文に語送りのNULが無く失敗した。導入後は両寸法で通常・逆SBAの登録順、独立欄、Open DBCSのSO/SI・ペア、単独と子SBAへのD9/54、カーソルとMDT、次のWTDを確認した。

## T4

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各608件が通過し、失敗とignoredは0件。LinuxのClippyも通過した。導入前の試験は複合UnicodeのSFで失敗した。追加6件は区間SBAと宣言幅、長い返送指定、完全な字、EBCDICの可逆なフォールバック、明示長TD、rawとcookedのNUL差、固定幅返送の拒否、補助平面・明示NULの保存と復帰、WCC消去を確認した。R1の未閉鎖SOは修正前に拒否されず、実送信バイトの状態を使う修正後にReplyCapacityとなった。従来のUnsupportedFeature想定の空欄試験を、空のTDでSBAだけを返す契約へ更新した。

## T5

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各614件が通過し、失敗とignoredは0件。LinuxのClippyも通過した。導入前はUnicode継続欄の打鍵がUnsupportedFeature。追加6件で局所有効幅、補助平面、Open・Pure・Only・Either、Field Exitの接尾部消去、Dupの区間別の返送単位、明示NUL、有効幅に基づく語送りとAIDを確認した。F10は両入口36件ずつで、Unicode区間の有効末尾とEBCDIC区間からの継続を区別した。

## T6

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各619件、LinuxのClippyが通過した。追加5件で、挿入と登録順・逆SBA、DeleteとBackspace、補助平面文字の完全な削除、満杯時の原値維持、Open・Pure・Only・Eitherの挿入を確認した。導入前に挿入と削除の公開試験2件がUnsupportedFeatureだった。F11ではACSを両入口18件ずつ駆動した。

## T7

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各620件、LinuxのClippyが通過した。公開TCPはUnicode継続欄の語送りで子へ移るカーソルを確認し、合成ホストとの全保存・消去・復帰後にNULを打鍵した。Enterの加工READとホストの生READで、両返信に共通する先頭のSBAとTDの長さ、空きの変換、明示NULをバイト単位で検証した。両OSでNode.jsのないPATHから再生プローブを起動し、保存・復帰後にUnicode子を打鍵し、全角Unicode文字を含むTDが一つ返ることを確認した（verification/t7-public-probe.json）。専用DSMとD9/70の残条件は正式検証の記録と移行台帳に残す。

## T8

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各621件、LinuxのClippyが通過した。修正前は先頭と子のU+FFFFが変更READから欠落した。修正後は全体保存・消去・復帰後に両方返り、子の後半列を指定したDeleteでその文字だけが消えた。ACSの別入口・両寸法で各6件を確認した（verification/acs-unicode-reserved-values.json）。
