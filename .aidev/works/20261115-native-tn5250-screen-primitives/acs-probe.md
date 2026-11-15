# ACS合成観測の再実行

rootが実原典を直読し、所有する自作harnessをscratchで実行した。source/class/jarやデコンパイル表現はrepoへ取り込まない。出力は合成数値/結果のみで、host本文や識別子を含まない。

- jar: `/tmp/ts5250-rust-acs-reference/acshod2.jar`
- 自作harness: `/tmp/ts5250-rust-screen-reference/ScreenFacts.java`
- 実行: `java -m jdk.compiler/com.sun.tools.javac.Main -cp <jar> <scratch>/ScreenFacts.java` 後 `java -Djava.awt.headless=true -cp <jar>:<scratch> ScreenFacts` を別JVMで2回
- ECLSessionはsynthetic loopback設定で作るだけでconnectを呼ばない。actual PS5250.setAttributeToPlanes(32..63,0)後のColorPlane/ColorAttributesPlane/ExfieldPlaneを読む
- actual Field5250をprotected constructorへreflectionして作り、checkAlphaOnlyChar/checkNumericOnlyChar/checkDigitsOnlyCharに全65536 charを投入。結果は許容範囲の数値として保存
- checkModulusFieldへ2種×700case。各100caseはASCII2桁全数、残600caseはseed5250のJava Randomで長さ2..30の合成UTF16。raw field全域が対象で、JavaScript wrapperのtrimはこの観測へ導入しない
- 2runのraw131894byteは完全一致。SHAとharness/actual jarのSHAはacs-screen-observations.jsonに保存
- ScreenText.classもscratchへ展開しCFRで直読。位置はresearchへ索引のみ残す

## FFT navigation

自作NavigationFacts.javaを同じcompile/run方式で別JVM2回。8layout×1920位置、next/previousを実FFT5250へ呼ぶ。Field5250/FFT5250 constructorへreflectionし、合成tableへ直接追加するため、hostがそのlayoutを作れるという観測ではない。位置はACS内部の0起点、原版snapshotは1起点へ明示変換し、range例外は元位置に留まる独立結果として比較。layout7は順序を反転した故意の不正定義で通常wire適用をバイパス。SO/DBCS/完全processBacktabの操作はこの観測では未実施。

root自作compare-navigation.mjsで原版distのtabPosition/backtabPositionと全位置を比較。layout0〜6は一致、layout7のみ1919位置で差。ACS表は定義順、原版の画面順/index順とは無条件に同じではない。未確認のhost送出を仮定して差を隠さない。

## SOと公開snapshot

自作ShiftNavigationFacts.javaを同じscratch/classpathで別JVM2回。actual PSへ合成FFTを設定、DBCSsession=true、HostPlane9=SO/14=SIとし、4種DBCS欄ごと全1920位置からprocessTabEx/processBacktabExを呼ぶ。ArrayIndexOutOfBoundsExceptionだけrange_exceptionとして記録。他の失敗はprobe全体失敗。CP37環境へフラグを注入した合成component観測で、ホスト/実キーの成功へ読み替えない。original wrapper比較でもflagを隠さずSOセルとDBCS種別を組んで1起点を明示変換した。ECLPS.IsSOCharはjavapのactual bytecodeもrootが確認した。

## 公開値の自己点検

自作PreparedModulusFacts.javaへ1400合成値をECMAScript trim後にkind:UTF16hexのstdinで渡し、actual Field5250.checkModulusFieldを別JVM2回呼んだ。長さ2未満は公開wrapperの先行成功。2run完全一致・原版1400件一致。rawと準備後の差を隠さず別の観測ファイルに記録した。
