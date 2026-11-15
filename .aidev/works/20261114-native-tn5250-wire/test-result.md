# 検証記録: TN5250 wire

## T1: 実装前の保存契約
- 原版pure/ordered callbackの合成観測6,428件。protocol1,513 / device167 / vocabulary415 / NVT-startup2,132 / environment85 / telnet2,116
- 分類はoriginal_replay5,659 / intentional_correction676 / js_observation93。意図した差のold outcomeはRustの正解へ読み替えない。missing/短いseedはAuthRequest(None)をcallerへ返すためauth-missing-seedに分類する
- rootは独立した新規ディレクトリ2か所へ再採取し両者19,250,258byteが完全一致。SHA256 `52707ae4ed21d1d3e2fac7ae4f6f1a68043d6cec6ae108a22bd99db7fc0b460a`。採取器の作者採取とは別経路
- root独自のframe構成で3桁device巡回2系列×46,658callを原版から再計算し保存SHA256と一致。上位4byteのUTF16unit長・各unit BE2byte・retry1byteを逐次hashへ供給した
- rootは凍結fixtureと再採取2個の一致、原版133file指紋、tag308,682nodeのIEEE754/UTF16/RLE構造、独立目標の出所と合計を検査済み
- rootの隔離copyへrestore故障/投影故障をそれぞれ注入し、original例外へ化けず採取全体が失敗して出力未作成となることを確認
- root CLI負例5件（引数無し/不足/既存dir/原版内/過剰引数）は全拒否・stdout無し・固定stderr。既存canary不変、原版内出力無し
- 独立目標は12family / 6,495case / 36,358check。8観測文書のSHA256・全case/check合計をrootで照合済み。checkは比較すべきpropertiesの数で、製品試験合格数ではない
- token generation枯渇は有限public手順で到達できないため未解決目標として保存。T7のprivate test seamで確認する
- ACSは実JVM2回の独立観測、source直読とprobe条件はresearch/acs-probeへ記録。実機匿名数値はlive-evidenceで、今回Rust未実装なのでRust比較は未実施

## T2: 共通型・予算・raw UTF16
- Linux/Windows MSVCの両方で新crateの6試験が全成功。保存済みuppercase21例をNodeなしで再生し、孤立surrogate・補助面・I-dot・展開上限も確認
- rootは全workspace fmt、package all-targets clippy（offline/locked、-D warnings）、package testをLinux/Windowsで確認。Windows GUIはこのtaskの対象ではなく起動していない
- Linuxのcompiled test binary2本をPATH=/no-node-runtimeだけの環境で直接実行し、同じ6試験が成功。通常依存treeはtn5250→baseのみ
- 作者の隔離された4変異（overflow、複合課金の部分更新、孤立surrogate置換、uppercase1例脱落）は検出され、元sourceへ全byte復旧後に試験が再成功
- rootは変更したmodel/limits/text/試験を直読し、logical上限10種類、zero/exact/+1/usize overflow、複合失敗時のcounter原子性、raw優先でも保持valueを免除しない集計、Debug秘匿を確認。独立taskcheckは0件

## T3: byte/GDS・全定数・AID
- Linux/Windows MSVCで全13試験（foundation6、protocol7）が成功。保存されたnormal protocol1,462件とAID293件（37名/全256byte）を全再生し、operation別の厳密件数を検査
- 共有試験補助はnormal5,659件のargs/outcomeとraw UTF16/RLE/IEEE bit/own undefinedを往復照合。数値の範囲外/負零/2^64を型へ暗黙変換しない。JSONの整数/float表現差はIEEE bit比較に限定して扱い、余分なtag二重展開を除いた
- rootは両OSのfmt/clippy（all-targets・offline/locked・-D warnings）/testと通常依存treeを確認。Linux compiled binary3本もPATH=/no-node-runtimeだけで直接実行し同じ13試験が成功
- readerの1byte u16失敗消費/borrow/usize overflow、writerのzero/exact/+1と失敗原子性、GDS最大payload65525/超過65526・全header借用/Debug秘匿・既定flag2=0/negative形を確認
- 作者はpartial-u16、writer exact-limit、GDS最大長の3変異を対応する試験が拒否することを確認しsourceを全byte復旧。復旧後の全試験/clippy成功。独立taskcheckは0件
- rootはA4/A5原版のbytes/gds/constants/telnet constants/aidとACS DS5250::tokenizeData/sendAid/sendAllを直接確認。ACSのflag2は応答種別で異なるというclass事実であり、新たな実機送信試験の結果とは主張しない

## T4の追加観測（製品実装の合格ではない）
- rootは既知A2/A5原版と実ACS AutoDeviceName5250のwalker、DS5250/DS5250Pの型番選択とNVT5250 printer変数表/insertVariableを直接確認
- missing/空/合成providerとUnicode keywordの9case/27nameをACS別JVM2回・原版Node別process2回で採り、2実装・計4回の出力が完全一致。acs-device-missing-observationsとacs-probeの自作harnessへ保存。外部のホスト/OS identityは入力しない
- 改行10/13/8232/8233が末尾/数字suffixの手前にある8caseを原版Node別process2回で採り、いずれも名前末尾へASCII2を追加。device-helper-boundary-observationsへsource指紋と保存。これは当PJのplain retry拡張でACS機能ではない

## T4: 装置名・型番・プリンター申告
- Linux/Windowsでcrate全20試験が成功（新規integration6/private単体1、既存13）。原版typed223例（device151、型番/申告72）をoperation別の厳密件数で再生。device内のdigest2例は各46,658名/UTF16 framing/retry境界の全巡回を検査
- 保存ACS12系列×40名、追加missing/empty/Unicode9case×3名、改行8境界が一致。printer4組は生成した宣告表を試験側のwire投影で照合し、製品ENV要求処理の検証には読み替えない（T6待ち）
- zero/極小/総入力/保持名の予算、constructor負room・entropy、next拒否時の採番/current原子性、None/空、Debug秘匿、HPT Some(empty)・raw trayを検証
- 作者7変異（seed範囲、room座標、先行state更新、tray raw、JSON float parser、constructor preflight、数値書式）は全検出してsourceを全byte復旧。root precheckで派生sessionの総量検査をVec確保前へ移し、再成功
- rootは両OSfmt/clippy（all-targets/offline/locked/-D warnings）/crate test/通常依存を確認。Linux compiled binary4本をPATH=/no-node-runtimeで直接実行して20試験が成功。通常依存はbaseと固定ryu-jsのみ
- 共有serde feature変更に伴いworkspace全体も回帰確認。Linux87試験/Windows86試験が成功。OS別既存試験数の違いをwireの差とは扱わない。独立taskcheckは0件

## T5: NVT WTD・起動応答・コード語彙
- Linux/Windowsでcrate全25試験が成功（新規5、既存20）。normal2,151例＝NVT1,552/連続1/startup parse563/語彙35を厳密件数付きで再生
- ACS独立3,072caseは全出力byteと次cursorを比較。固定95byte表、signed remainder/truncとi32初期境界、両geometryの全byteを確認
- geometry不正4組、InputBytes/NvtOutputBytesのexact±1・zero/default超過、失敗時cursor原子性、空入力/最小geometry、同walker事前計数を検証
- startupは全切断長、CP037の$、先頭space/内部NUL保持・生末尾00/40除去、full fields両方が揃う条件、候補と既知code policy分離、29語彙の列挙順/成功3・prototype unknown・Debug秘匿を確認
- 作者3変異（signed remainder、失敗時cursor先行更新、raw NUL末尾trim）を検出してsourceを完全復旧し再成功。rootは全newcode/testsと原版A3・ACS対応methodsを直読、独立taskcheck0件
- rootの両OS fmt/clippy（all-targets/offline/locked/-D warnings）/test/依存treeが成功。Linux compiled binary5本をPATH=/no-node-runtimeで直接実行し同じ25試験が成功。codec consumer追加と同時に既存ebcdic依存だけを追加、Sessionの起動採否は実装していない

## T6の追加一次観測/独立goal補正（製品合格とは別）
- USER15caseをACS constructor/public receive別JVM2回・原版別Node2回、実受信側ACSも別JVM2回で確認。uppercase後USER12unitはACS NoAuth、内部space保持・全unit低8bitという事実を保存。raw FF aliasのSB配送0/修正版1を確認。実ホスト認証の検証ではない
- Legacy password5caseも原版別Node2回と実ACS受信側別JVM2回で測り、00/FF aliasを低8bit後にescapeする独立targetを保存。sourceの先頭codepoint unitという拡張は維持し、Unicode passwordの実ホスト認証は未確認
- environment-wire:74は78例のliteral parityと別に意図差として旧値/修正版の両方を検査するscope overrideを保存。元fixture SHA/6428観測は不変
- T1 env-edge-0の誤goalだけbyte16を復元。rootの原版answerEnvSend別Node2回と修正後全frameが一致。ACS観測や他case/check数は変更していない
- 既存intentional UTF16 environment6scenarioもexplicit full-frame targetを保存、associated3は旧値一致、device/custom3は全unitとIAC修正の差がある

- 追加一次照合でFailed SUBSPWの誤goalを検出。actual ACSのseed欠落2経路×別JVM2回、原版の失敗2経路×別Node2回ともVALUE1付き空値。D25によりT1 goal/製品特例を訂正。修正前OS40試験とtaskcheck0件は、この規則の合格証拠とはしない

## T6: ENV要求・認証設定の準備
- D25修正後、Linux/Windowsでcrate全41試験が成功（新ENV16、既存25）。各OSのfmt/clippy all-targets（offline/locked、-D warnings）/test/通常依存treeもrootで再成功
- 保存environment85例を全て実施。81例は旧値そのまま、4例（74と79〜81）は独立修正版との一致と旧値との不一致を検査。76〜78のassociated3例もsourceどおり比較し、UTF16という理由だけで比較から落とさない
- USER15caseをLegacy/Substitute Ready/Substitute Failedの3経路で完全payload/frame比較。Legacy password5case、実ACS失敗2経路の空VALUE付きSUBSPWも比較。Failedにplaintext fallbackやVALUE省略を加えない
- 既存の独立prefix/seed4、printer4、Unicode ENV6を製品ENV helperから生成して照合。terminal-type3caseはT7へ残す。認証を待つ前にDEVNAMEを評価せず、問い合わせ回数だけ採番する
- 全入力/正規化後/実保持文字・raw/value双方・変数件数、未使用envの入力費用とdrop、response拒否時の採番/current復旧、framing overhead/FF doubling込みの予算、secret Debug/非保持を検査
- 作者の境界変異を検出/復旧。旧誤goalを固定したVALUE省略の逆評価は無効とし、D25の正しいVALUE省略変異を新たに拒否する回帰へ置換。無関係の変異結果を修正後の意味へ数え替えない
- Linux compiled test binary6本をPATH=/no-node-runtimeで直接実行し同じ41試験が成功。T7のengine/parser/token・非同期lifecycleは未実装であり、この合格には含めない

## T7の追加一次観測（製品合格とは別）
- ACS Telnet.receiveへSB内command全256値を合成入力し、別JVM2回の完全出力が一致。既存9行も全一致。全切断点0..9の2,560分割も別JVM2回、unsplitと全response/data/EOR/error一致。自作sinkはDS適用前のdata/EORと送出bytesだけを記録し、実ネットワーク・認証・画面の成功とは主張しない
- acs-sb-observations.jsonとacs-probeの自作harnessへ保存。unknown standalone IACの情報保持例外と、SB途中のoption byte消費は別規則として照合する

## T7: duplex engine・認証待機・閉鎖・mode境界
- rootのLinux/Windows MSVCでcrate全65試験が成功（private単体2、device6、安全14、ENV16、foundation6、protocol7、startup5、telnet9）。両OSのfmt/clippy all-targets（offline/locked、-D warnings）/test/通常依存treeも成功
- 原版normal1,451 traceを送信frame/byte/順序の無加工比較で再生（feed1,476/send256/close62/resolve37/reject2の計1,833操作）。Promise完了前caller snapshot39を明示し、Rust complete後getterは別途直接検査。全原版通常再生のeffective合計は5,658、T6のscope override1件は独立補正として維持
- 原版intentional659はsb-control559/option-duplex66/pre-neg-eor12/close-auth11/auth-missing-seed9/nvt-reentrant1/limits1を厳密集計し、旧値へ合わせず独立目標で該当意味を検査。659件すべての旧outcomeがRustと一致したという主張ではない。JS-only6も別分類のまま保持
- 保存goal option3,070（保存checks28,678、分割variant15,350）、frame265（795、分割2,147/途中EOF1,882）、mode14（96）、継続2（8）、auth9（60）、resourceのengine部分15（51）、ENV4（4）、Unicode9（9）を実行。check数は保存goalのunique比較定義で、分割variant分を掛けて合計へ水増ししない。resourceの残りpure7件はT3/T5の独立境界へ対応する
- actual ACS SB全256行もRustの分割variant2,816からreplyとpending data effectを比較。これはT1の6,495独立goal件数への追加集計ではない
- 独立作者の安全14試験は実event件数・owned byte・closed/foreign/replay/drop後token・二連auth・各retained/percall予算・Debug秘匿を直接assert。generation overflowはprivate seamでProtocolError/閉鎖/全receiver容量0を確認し、T1 unresolved targetへ製品の公開書換APIを加えず解決
- 作者4変異（片方向record成立、SB破棄、foreignをgenerationだけで受理、fatal feedを閉じない）を専用試験が拒否し、engine全byteを復旧後に全試験/format/clippyを再成功。ENV残headroomは確保/採番前に検査し、公開errorにはconfigured全call limitを返す
- rootはnew engine/tests全体とprivate連携差分を直読。Linux compiled test binary8本をPATH=/no-node-runtimeだけで直接実行し同じ65試験が成功。独立taskcheckは0件。実socket/完全Session/暗号計算はこのpure engineの合格に含めない

## T8: bounded JSON probe・両OS Nodeなし・live比較
- 新wire_probeは6familyと閉じたjobs schema、raw UTF16/bytes、内部opaque tokenのindex参照、owned ordered eventsとcaller dispatchの破棄件数を提供。library typed errorと入力全体の固定拒否を区別する
- stdin1MiB+1検出/全jobs+steps65,536/全出力8MiBを検査。巨大な全結果Valueは作らず、arrayの正確長とstringのcount passをserialization前に検査し、全job完了後の1JSONだけstdoutへ返す
- Linux/Windowsで明示examples build後、全targets74試験（既存65＋黒箱8＋example unit1）が成功。rootのfmt/clippy all-targets/offline/locked・通常依存treeも成功。runtime依存にJSON/暗号/transportを追加していない
- 両OS compiled test binary各10本をNode無しPATHから直接実行し同じ74試験が成功。黒箱8試験1回あたり128 child起動（成功11/固定拒否117）で、stdin exact/+1、全操作exact/+1、engine TTとNVTの2経路の出力超過、nested unknown/missing/type/range/負零/非finite/余分CLI args、UTF16孤立unit、seed/token/dispatch、決定性を検査。表示件数を分割/反復分のunique件数へ水増ししない
- 7変異を検出しsourceを全byte復旧。内部array/stringの事前検査2変異はprivate unitのbuffer不変assert、外部stdin/op/output/dispatch/tokenの5変異は独立黒箱が検出。黒箱だけでallocatorの実測や確保前判定を証明したとは主張しない
- taskcheck前の作者調整は無根拠start_index35をdesignの9へ訂正、試験作者のdeclaration行数期待7をpure ownerの6へ訂正。ENV追加DEVNAMEとは分離する。独立taskcheck round1は0件
- rootはexample/CLI試験全体を直読し、private wrapperでfreeze済み両OS binaryと実ACSを実機受信へ当てた。2runとも受信6chunk/1,017byte/2record、原版/ACS/両Rustの8応答122byteがframe順・各byteで一致、Rust2recordも原版と全byte一致。匿名数値だけlive-evidenceへ追加し、T1の旧観測は保持
- 実機は元reference TCPだけで接続、Rust/ACSは同じ受信chunkのpure replay。ログイン/ホスト資産の明示作成/変更なし。NVT event0なのでlive NVT、描画/完全Session/Windows直接TCP/host job CCSIDは未確認。型番/CCSIDはcaller申告条件として記録

## T9: 文書・親同期
- 契約README/公開APIと差分・6family例・再採取/Windows手順を追加し、root READMEとAGENTSのexamples事前build条件を同期。通常library/製品codeには変更なし
- docs作者とrootがJSON例をNode無しcompiled probeへ当て6familyとknown結果/close後errorを確認。rootの相対link41件、fixture19,250,258byte/SHA不変も成功。作者は133source指紋記録・依存tree・buildを確認。Windows手順をこのdoc taskで新たに実行したとは主張せず、T8の実OS証拠へ接続
- 親にT10-1を未完了で追加、T10の既知pure範囲と未着手領域を明記。最終workspace/native/test/review/deliver待ちを維持し、親全体を承認しない
- 独立taskcheck2roundとも0件。rootはround1後にwire文字のfield別低byte/ENV escape/最終IACを明確化してD30へ記録、round2で再確認。root明確化を独立指摘件数へ混ぜない

## 未実施
T10の全workspace凍結後両OS回帰・native smoke・再度の凍結後live比較、最終test/review/deliverは未実施。この記録を全移行完了へ読み替えない


## 失敗の証跡: T10 round1 Windows native focus

全workspace/compiled/両OS初期起動は成功したが、Windows SCS nativeのmain-focusで実document focusを取得できずexit1。未合格のまま環境/実装経路を調査する。

```text
$ python3 /tmp/ts5250-scs-final-windows-native.py
{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
{"scs_windows_helpers":true,"invalid_shapes":true,"owned_endpoints":true,"bounded_cdp":true,"child_environment":true,"early_cleanup":true}
{"stage":"main-focus","reason":"native_document_focus_failed","event":"scs-native-failed"}

```


## T10: 凍結後の全体検証（Windows入力desktop復帰待ち）

| 検証 | 結果 |
|---|---|
| Linux workspace fmt/build/all-targets clippy/test | 141 passed / 0 failed / 0 ignored、26 binaries |
| Windows MSVC workspace fmt/build/all-targets clippy/test | 140 passed / 0 failed / 0 ignored、26 binaries |
| Linux compiled全26本・Node無しPATH | 同じ141試験が成功 |
| Windows compiled全26本・Node無しPATH | 同じ140試験が成功 |
| Linux native起動 | 5case成功 |
| Linux SCS native | 4case / 84step成功 |
| Windows native起動 | 5case成功 |
| Windows helper collection | 2 collection成功 |
| Windows SCS native | main-focus失敗1、残り3caseは未実行。4case全体が未合格 |
| 凍結後live | 2runとも5chunk / 1,017byte / 2record、原版/ACS/両OS Rustの8frame / 122byte一致、Rust record一致 |

workspace/compiledは同じ試験の再実行なので二重に合格件数を加算しない。各CLI8試験内の128子起動やnative84stepもunit件数へ加算しない。CPU側は製品コード不変のため成功結果を維持し、Windows SCSの実フォーカスを満たすまでT10を完了にしない。

実行順はworkspace両OS→compiled両OS→Linux GUI終了→Windows GUI。GTK中にWindows CLIを重ねていない。明示examples buildはSCS/TN5250双方で行った。rootのoutside driversは各Cargo commandをoffline/locked・jobs2で実行した。

### 受け入れ基準ごとの途中判定
- AC1: pass — T7原版1,451trace、ACS option/frame/SB全値と分割/EOF、独立lifetime/close/送信の固定目標
- AC2: pass — T4採番/申告、T6全85 ENVとsource scope補正、USER/Failedの追加一次観測、secret計算とpure ownerの分離
- AC3: pass — T3/T5のGDS/reader/writer/定数/AID、startup/NVTの正常・境界・ACS目標
- AC4: pass — T2/T4/T6/T7の各上限/原子性/所有/close/token/Debug、T8 bounded JSON/private prewrite変異と独立CLI
- AC5: pass — 原版再採取2組/133指紋/immutable SHA、両OS全compiled26本のNode無し実行、通常依存ownerの維持
- AC6: pending — Windows SCSの実document focusが未成立。全体test承認・T10チェック・最終review/deliverは保留

### 起動確認（Linux、生出力）

```text
smoke: 20261114-native-tn5250-wire
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-legacy","steps":21,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)
```

既存smokeCommands2本を維持する。追加wire_probeは明示的な検証exampleであり、6family実起動・CLI128 child/各OS・Node無し全compiledで直接検査した。新しい製品GUI/server入口ではないため、既存native起動commandへ別GUIを足していない。

### Windows入力環境の調査

read-onlyのOpenInputDesktop/GetUserObjectInformationはScreen-saver、GetForegroundWindowは無し。別経路のSPI GETでもrunning=true/secure=false、WTS connectionはactive。途中診断で成功時に残るGetLastError=203を一度表示したが、成功APIの結果ではないので根拠に使わず、以後成功時0/失敗時のみerrorを読むよう診断を訂正した。

通常mouse moveと入力desktop上の専用thread mouse move、非secureの可視screensaver windowへのWM_CLOSEを試したが、Default復帰は確認できなかった。設定・desktop ACL・lockは変更せず、製品/テストassertも不変。ユーザーへ通常desktopの表示を依頼し、直近のread-only再確認もdefault=false/screensaver=true/foreground=falseだった。

GUIの合格に必要な実入力状態が無いためpendingにしており、ユーザー承認待ちを仮定した技術判断ではない。復帰したら同じWindows SCS4caseを再検証する。macOS/実端末入力・IME/印刷/PDF/clipboard・全Session等の既存未確認も維持する。


## 失敗の証跡: T10 round2 Windows main-verify-11

ユーザーの解除済み返信後、read-only queryでdefault=true/screensaver=false/foreground=trueを確認して同じWindows nativeを実行。main-focusは通過したがmain-verify-11でshared_probe_exception、exit1。原因を調査する。

```text
$ python3 /tmp/ts5250-scs-final-windows-native.py
{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
{"scs_windows_helpers":true,"invalid_shapes":true,"owned_endpoints":true,"bounded_cdp":true,"child_environment":true,"early_cleanup":true}
{"stage":"main-verify-11","reason":"shared_probe_exception","event":"scs-native-failed"}

```


## T9-1: ch参照の測定修正と変異
- rootのWindows2runでactual240ch=1715.390625、丸め済み1ch SVG幅7.140625の240倍は1713.75。別の1000ch reference/240ch reference/Canvas zero advanceが全て7.1474609375の字送りと一致。数値をnative-ch-rounding-observationsへ保存
- shared probeはfixed/hiddenでfontを継承する独立rulerからNchを直接測り、位置/paint領域/semantic幅の3箇所へ統一。center/縦位置/scrollと許容1.6は変更しない。常時最大1要素でfinally除去
- 修正後の両OS4case/84stepは各一度全成功。WindowsではtrustedInput/documentFocus/noNodePathもtrue。実anchorを3pxずらす変異は両OSpaint_positionが拒否し、旧丸め式復元の変異もWindowsが拒否。いずれもsourceをSHA c36b4c6f3e7635e34399b927d3e09120919375b31a2c5d0e45c469d605edf314へ全byte復旧
- 復旧後Linuxのaidev smoke2command/起動5case＋帳票4case84stepも成功。Windows復旧後のfull wrapperはmain-verify-10で例外となり、outside静的コード診断では別runのmain-verify-19がdocument_focus、さらにforeground取得の一時不成立を観測した。最初のmain-verify-11の具体codeは未確定であり、paint_positionと同一原因とは断定しない
- 位置参照の修正は製品HTMLを動かさず誤基準だけを直したもの。Windowsの実フォーカス安定化は別の追跡対象とし、T10/AC6の全体合格はまだ保留する


## T9-2 coding検証: owned window初期入力

PS5.1構文/C# INPUTサイズとmock guard suite成功。所有hit guardと部分挿入UP cleanupを除く2変異は意図したassertで失敗し、全sourceを復旧。rootはWindows実GUIを他GUIと直列で2回実行し、各runでlauncher5/helper2/SCS4case84step（main28、raw-legacy21、raw-paint22、width-mismatch13）成功。既存foreground/document.hasFocus/trusted入力条件は変更していない。rawログは一時領域 `/tmp/ts5250-wire-activation-windows-{1,2}.log`。利用者の途中入力があればcursor復元を行わず、OS hit判定から入力挿入までのスケジューリング間隔は残る。元main-verify-11の具体例外codeは未確定のまま保持する。これはcoding中の確認でありT10 test工程の最終承認は別に行う。


## T10 round3: 最終判定

9736e49でcontrollerを凍結しcross round2指摘0後、coding再承認→test開始を記録。製品Rustと契約/JSON probeに変更がないため、round1の両OS全workspace fmt/build/examples/all-targets clippy/testとcompiled実行、凍結後live2runを有効な証拠として保持し、影響範囲である両OS GUI smokeを直列で再実行した。

- Linux141/Windows140 unit・契約試験、両OS各26本のcompiled成果物はNodeなしで成功
- Linux/Windows各5起動シナリオ、各4帳票case84step、Windows helper2 collectionが成功
- 凍結後実機の同一受信断片に対する原版/ACS/両OS Rustの8frame122byteとRust2recordが2runとも一致
- 集計302 passed / 0 failed。内訳281 unit＋起動10＋帳票8＋Windows helper2＋実機比較1 scenario（2run）。再実行・子process数・各step数を加算しない
- AC1〜AC6: pass。AC6のWindows focus保留は本roundで解消。過去round1/2の失敗生出力は履歴として保持し、元main-verify-11の原因が確定したとはしない
- このroundでは失敗が発生していない

### 起動確認 round3（生出力）

#### Linux aidev smoke

```text
smoke: 20261114-native-tn5250-wire
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-legacy","steps":21,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)

```

#### Windows native wrapper

```text
{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
{"scs_windows_helpers":true,"invalid_shapes":true,"owned_endpoints":true,"bounded_cdp":true,"child_environment":true,"early_cleanup":true,"initial_input_guards":true}
{"engine":"native-webview2","kind":"main","steps":28,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"raw-legacy","steps":21,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"raw-paint","steps":22,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"width-mismatch","steps":13,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}


```

### 未検証の穴

macOS実機は無し。実socket/TLS/keepaliveの製品接続、完全Session/画面/編集/trace/PrinterSession/UI結線、実ホスト認証/IME/OS clipboard/実印刷/PDFはこのpure wire sliceの対象外で、親T10以降へ残す。今回の実機は表示交渉のみで、configured CCSIDをホストjobの測定値へ読み替えない。通常製品にはNodeを呼ぶ経路を追加していないが、旧Vue assetsの参照と全体フロントエンドbuild/testのNode排除は親の未完了事項である。
