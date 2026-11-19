# 検証 — TN5250のプログラマブルマウス

## T1

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各624件が成功し、失敗とignoredは0件。LinuxのClippyも通過した。導入前は合成WTDのD9/55がUnsupportedFeature。追加3件で有効長と次の命令、予約値、定義の累積・置換・解除、第一位置の上限、異常な定義と端数の前の値の維持、Clear Unit・Clear Format・D9/5Fの差を確認した。

## T2

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各628件、LinuxのClippyが通過した。追加4件で、ボタン・Shift、0x00の単発・二段階AID、加工・生・全欄・座標のみのREAD、待機READの第一位置、マーカーとホスト罫線、右端の両形状を確認した。実装前は公開二段階と単発に効果が出ず、R1の修正前は非最終行の右端で右辺の回帰が失敗した。F10のACSは両入口で次の行頭を更新した。Rustは元の行の右辺に枠を閉じ、返信の位置を保持する。

## T3

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各633件、LinuxのClippyが通過した。追加5件で、GUIの優先順、FCW 0x8A、Shift、メッセージ行のエラー解除、必須埋めと窓をまたぐ絶対クリック、プルダウン解除、自動AID送信後のカーソル復帰を確認した。実装前はバーと選択欄よりD9/55が先に動き、FCW 0x8AはUnsupportedFeature、エラー行以外も入力が受理された。F11のACS追加12件で窓の絶対クリックと選択欄のAIDを照合した。

## T4

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各637件、LinuxのClippyが通過した。追加4件でロック中の先着一件、ゼロAIDと二段階保留の拒否、別READへの予約、先行Enterとの順序および操作IDを確認した。実装前はロック中の単発予約の回帰が失敗した。F12は両入口の4経路で、解除時にREADがない場合の先行AIDの扱いを確認した。

## T5

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各642件、LinuxのClippyが通過した。追加5件で既定500msとネイティブ指定、期限と操作IDの照合、発火一回、二段階と座標、D9/55の定義解除、別AIDとClear Unit・SysReq、受理後の施錠とREADを確認した。再生セッションで仮想時刻を249msと251msへ進め、通常の100ms通信作業期限から独立した版公開と正確なワイヤ一回を確認した。F13のACS追加32件を記録した。

## T6

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各647件、LinuxのClippyが通過した。追加5件で定義と二件のFCW 0x8Aを全・部分復帰し、マーカーの範囲、確定済み二段階AIDと一回のREAD、重複など十種の不正保存によるロールバック、古いタイマー・施錠中の操作の破棄、ローカルSysReqでの組の保持を確認した。F14のACS追加24件を記録した。

## T7

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各648件、LinuxのClippyが通過した。新しい公開TCP試験で版の拒否、無効な座標の拒否、同じ表示内のマーカー、全画面の保存・復帰、新規の二段階操作による第一位置を含む返信、および期限待ちでの切断を確認した。両OSでNode.jsなしのPATHから公開再生probeを起動し、復帰した定義によるAIDのワイヤを照合した。PUB400専用DSMとmacOS実機は未確認。D9/70申告とTauriでの実画面入力はT10-18へ引き継ぐ。
