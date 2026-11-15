# タスク検証記録

## T1: screen基礎（2026-11-15）
- screen専用error/resource/7limitsと原子的Budget、checked geometry/明示wrap、32attribute/7色/CS/hidden例外を追加。Node/外部/runtime依存追加無し、既存wire型/予算は変更しない
- Linux/Windows TN all-targetsは各71試験（従来67+新primitive4）、fail0。Windows examples事前build、両OSclippy -D warnings、fmt/diffcheck成功。root Windows driver scratch /tmp/ts5250-screen-windows.py t1、ログcache native-screen-t1-*
- rootは通常tests/dataの32numeric rowが実ACS二run観測と同一なことを検査。unknown224属性拒否、hidden/CSの明示集合、4geometry全位置のroundtrip/wrap、zero/exact/overflow/composite原子性とsafe診断をnative直接検査。vector内件数をCargo4へ足さない
- 4変異（geometry exclusive-end/limit exact/複合課金の部分更新/hidden2F色情報破棄）をassertが検出、全source byte復旧後に最終4試験再pass。独立taskcheck T1 round1 CHECK ok/FINDINGS0
- 実画面の新model/欄/参照/入力規則や実端末は未実装。既存native GUIはT6で必要回帰とし、本taskの71件をUI/Session完成の証拠にしない

## T2: native欄metadata（2026-11-15）
- native FieldSpec/FFW8shiftと各flag/adjust/実効field-exit、4DBCS種別/continued/progress/Unicode/self-checkを追加。本文/旧stringID/旧shape受付を持たず、全体progress解決はT3へ分離
- rootがactual ACS Fieldの270length組合せと全65536FFW×11predicateを別JVM2run確認。長さの条件優先をD5で訂正し、DBCS Only/Pure/Either＋M10/M11の34桁を許容。通常testへnumeric270目標と65536件のbitmask binaryを切出し、source/hash/意味を明記。compiled libraryはACS/Java/Nodeを呼ばない
- Linux/Windows TN all-targets各77件（従来71+新field4+root独立数値2）、fail0。両OS examples事前build/clippy、fmt成功。Windows scratch driver t2-finalとcache native-screen-t2-final-*。root新testのchunks_exact lintをas_chunksへ直し、最終両OS再pass
- 範囲/短DBCS/continued跨行/progress0の4変異と旧blanket33への戻しを作者が検出・byte復旧。rootもeffective-exitを明示bitだけへ戻す変異を独立ACS65536targetが検出し完全byte復旧、最終全77試験pass
- Unicode返却byte上限はOption<u16>、未指定None/Some0拒否。未知CCSIDはmetadataとして保持し実encoding可否は後続validatorが判定。独立taskcheck T2 round1 CHECK ok/FINDINGS0。root数値vector件数をCargo77へ足さず、実キー/完全DS/Sessionの完成へ読み替えない

## T3: private画面と秘匿済みsnapshot（2026-11-15）
- RawGlyph1..4byte、typed cell/physical columns、immutable owned Screen、private raw/全欄metadata、masked PublicWalkerとraw無しPublicScreenを追加。意味文字/物理桁を分け、private raw保持を内部assertで確認
- Linux/Windows TN all-targets各87試験（T2から新model integration9+内部raw1）、fail0。両OSexamples build/clippy、fmt/diffcheck成功。Windows driver t3とcache native-screen-t3-*。新UI/Session/I/O追加無し
- hiddenは全cell属性/全重複欄の和集合をTwo/Trail両側へ閉じ、row/field境界でもsnapshotの両桁をBlankへ。visible/hidden共にDebugは本文/rawを出さず、無効Controlを含む全256値も分類だけへ伏せる。public fields borrowは本文を持たないmetadataのみ
- constructorの全新規cache確保前にCells/Fields/RawBytes/unmasked UTF8/Workを検査。Workは実際の欄mask走査も含め3n+3f+hidden範囲長合計+2Two、snapshotは2n+f。出力前のmasked UTF8も検査し、失敗後の再成功/元Screen不変を直接試験
- 5変異（span OR/hidden欄適用/raw課金/snapshot emit work/globalprogress）を検出・source byte完全復旧後に再pass。独立taskcheck T3 round1 CHECK ok/FINDINGS0。privacy用cacheはimmutable派生情報で、旧glyph等の二重保存ではない

## T4: 画面参照・検索（2026-11-15）
- FFT欄参照/進行・text/row_text・CS境界・overlap可能なscalar KMP検索を追加。共通masked walkerを使い、検索結果は物理start/exclusive end。query長のprefix/ringだけを持ち、Matches/emit Workの検査前に結果Vecを確保しない
- actual ACSのFCW8800とclearFFT経路を二JVMで追加確認。D7でProgressionの未指定/Sequential/Toを分け、D8でNavigationState.cursor_progressを欄から独立保持。旧Option adapterや推論による互換入口は置かず、constructorと全呼出側を同時更新
- 保存numeric目標は通常試験へ分離。受理する6layoutの23040方向比較、SO4種の15360比較、進行状態20ケース、検索48ケースに一致。拒否する2layoutを全位置比較の実績へ算入しない。完全PS keyboard dispatcherは未実装
- Linux/Windows TN all-targets各95試験、fail0。Windows examples build/test/clippy exit0、Linux fmt/clippyは別途成功。Windows driver t4、ログ /tmp/ts5250-screen-t4-windows.log。数値比較件数をCargo95へ足さない
- 5変異（欄からglobal推論、text emit Work、KMP overlap、Matches課金、Two span長）を検出しsource byte復旧後に再pass。独立taskcheck T4 round1 CHECK ok/FINDINGS0

## T5: 静的文字規則とhost byte検算（2026-11-15）
- ACS/JVM21.0.13.0.3のBMP分類をnumeric rangesから独立実装。各分類63488 valid scalarを全照合しalpha2812/numeric375/digits371を確認。source signed72観測はtyped charとして66件実行、孤立surrogate6件はRust char型の対象外と明示し、gates3件を確認
- FFW/relative slot/form/物理幅/符号policyとCCSID可否を別々に検査。純DBCS300/16684は所有codec factoryを直接使用。暗黙大文字化/trim/host現在文字免除を置かず、Unicodeは欄CCSIDをLfで1scalarのみ符号化。欄全体のmax_return_bytes/完全editingはD9の未実装範囲
- root actual ACS byte1410目標を別JVM二run採取、長さ1も実際のField.checkModulusFieldで確認。scratchのFCW/count/直接lower呼出誤りは最終採取前に訂正してresearch/evidenceに記録。通常testへnumericだけを保存し全件一致、long256/exact-1/zero/失敗後再利用も確認
- Linux/Windows TN all-targets各101試験、fail0。両OSfmt/clippyとWindowsexamples build成功。Windows driver t5と /tmp/ts5250-screen-t5-windows.log。6新試験を分類/数値件数と別に集計
- 6変異（符号+の受理、Two幅overflow、SBCS置換許可、nibble>9扱い、M10引9欠落、checksumWork欠落）を検出しbyte復旧後再pass。独立taskcheck T5 round1 CHECK ok/FINDINGS0
- 作者の初回自作codec期待（290がlower-a非対応）は実codecと食い違い、製品を変えずdotless-ı/37による無変換境界試験へ訂正。主張は静的判定であり実キー配置/IME/ホスト送信の合格ではない

## T6: 全体検証と後続への引継ぎ（2026-11-15）
- 両OSでworkspace fmt/build、SCS/TN examples build、workspace all-targets clippy -D warningsを成功。Cargo全体Linux159/Windows158、fail0/ignore0。既存Unix専用symlinkで差1。各32 compiled test executableをPATHからNode除外して直接再実行し159/158成功（再実行を317へ足さない）
- Linuxはuserspace Xvfbの専用X11画面でaidev smoke2commands成功、起動5case/SCS4case85step。終了後にWindows WebView2を直列実行し起動5/SCS4case85step/helper2成功。focus/trusted/所有境界のguardは維持。GUI結果は新screenの実端末編集/IME/印刷結線の証明にはしない
- 公開native-screen-model.md、README/AGENTSとnative-datastream-handoffを同期。親T10は未完了、完全DS/editing/READ/Session/transport/trace/PrinterSession/新UI、max_return_bytes返却検査等へ残す。通常試験はACS/Java/Node/元repo無し
- test-result.mdへAC1–AC6対応と実smoke生出力、数値目標と試験本数の区別、未検証範囲を記録。macOS実機、OS IME/clipboard、実印刷/PDF、長時間運転は未確認
