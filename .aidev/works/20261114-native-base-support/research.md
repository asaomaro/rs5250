# 調査: baseの共有設定・ログ・診断

## 調査の問い
- Q1: 残るbase公開機能と入力・共有参照・エラーの契約は何か
- Q2: 装置属性をACS原典と別経路で確かめられるか
- Q3: Rustでlive bindingsと遅延factory切替を、再入/thread安全とI/O非依存を保って提供できるか

## 判明した事実
- F1: `packages/base/src/index.ts` とsrc各ファイルをrootが直読。残りはlog/device-env/tcp-keepalive/evidence-fontsとerrors内のdescribeSocketError/withSocketHint。tcp-keepalive自体は純粋な引数検証で、socketを操作しない
- F2: `device-env.ts::DEVICE_ENV/deviceEnvFor` は8 CCSID。37=USB/37/697、273=AGB/273/697、930・5026=JKB/290/1172、939=JPB/1027/1172、5035・931=JEB/1027/1172、1399=JPE/1027/32000。930のkatakanaだけ332へ差替え、5026には適用しない。290/1027/未知はundefined。codecのalias canonical化をここへ持ち込めない。通常は共有object、930/katakanaだけ新object（原版pure実行でidentity確認）
- F3: rootがACS `CodePage(Properties,boolean)/getKbdType/getHostCodePage_CharSet/codePagesMap32705250` と `NVT5250::getHostDeviceOptions` の原典をscratchで直読。自作DeviceEnvProbeでCodePageと別ECLSession/NVT5250構築の2経路を実行し、37/273/930EX/930Katakana/939/1399がF2の値と一致。1399のraw65535がNVTで32000へ置換される。StartCommunicationは呼ばず、ホスト接続なし。acs-evidence.jsonに数値と設定を記録。legacy aliasesを有効ACS UIとして比較した結果ではない
- F4: `tcp-keepalive.ts::tcpKeepAliveArgs` は時間を整数・1000〜32767000ms・1000倍数、countを整数1〜127に限定。戻り値はmsのまま[true,delay,interval,count]、時間をcountより先に検証。field null/undefinedは既定60000/1000/10、NaN/±Infinity/負0/小数/string/boolはRangeError。container undefinedは既定、nullはTypeError、number/bool/array/stringは実行上既定だがTS宣言外。57 field/6 containerの原版pure観測に基づく。rootも最小/最大/明示null/NaN/Infinity/負0/時間優先の9境界を独立に実行し全一致を確認。NaN/InfのJSON直列化はnullになるのでtagged入力が必要
- F5: `errors.ts::describeSocketError/withSocketHint` は8コードを6説明へ写す。EHOSTUNREACH/ENETUNREACH、ETIMEDOUT、ECONNREFUSED、ENOTFOUND/EAI_AGAIN、ECONNRESET、EPIPE。未知/undefined/小文字/余白は説明なし。既知時は元message + space/em dash/space + hint、空messageにも付与、重複排除なし。code/causeを変更するhelperではない。原版tests socket-error-hintをrootも直読
- F6: `evidence-fonts.ts::EVIDENCE_FONTS/STD_MONO_STACK/evidenceFontIndex` は順序付き7候補 system/bizud/msgothic/hackgen/udev/plemol/cica。id/label/stackを保持し未知/undefined/空/大小文字違いはindex0。フォント検出やネット取得はしない。利用先はtn5250 screen-htmlとscs spool-html。rootが原版候補を直読した
- F7: `log.ts::childLog` は生成時factory0回、debug/info/warn/error/isDebugEnabledの各呼出しでfactory1回。bindingsをcloneせずlive参照し、取得済みchild/取り出した関数にも後からsink交換/resetが届く。factory・メソッド例外を捕捉しない。原版pure観測でも0→5回とmutable bindings、例外伝播、factory内setSinkと別logへの再入を確認した
- F8: 全tracked TS/JSのAST索引（alias/property call含む）でchildLog56呼出し。object literal54（空1、component文字列53）、既存bindings転送2。本番49=base利用22+base既定1+server自身25+起動転送1、tests7。動的/nested/getter/spread/非stringの実利用は0。ただし公開型Record<string,unknown>はより広い。実利用だけを根拠に公開bindingsをStringへ狭めたとは主張できない
- F9: rootが `packages/server/src/log.ts` / `main.ts` / `test/log-independence.test.ts` とhostserver frame-traceを直読。serverはstderr pinoを自前で持ち、base resetから独立する。mainがlibrary用のsinkだけを橋渡し、frame traceはisDebugEnabledで重い整形前に止める。本workでアプリ監査をbaseのno-opへ移さない。Rustアプリの監査実装は親T13へ残る
- F10: [Rust1.100 RwLock公式資料](https://doc.rust-lang.org/std/sync/struct.RwLock.html)をrootが確認。OS依存の優先で再入read/writeはdeadlockしうる。write中panicでpoisonしうる。read/write guardの寿命とcallback/Dropを分ける必要がある。[Any公式資料](https://doc.rust-lang.org/std/any/trait.Any.html)はstatic型の安全なdowncastを提供する
- F11: rootのRust scratch prototypeでArc/RwLock/BTreeMapとArc<dyn Any+Send+Sync>のlive bindingsを作り、型付きget・共有clone後のinsert反映、factory内のsink交換/別emit再入、旧factoryのDropからresetする再入を実行。さらに旧BindingValueのDropから同じmapへinsertするprobeも成功。5秒の外部timeout内にすべて成功。callback用Arcを複製してguardを解放し、旧Arcのdropもwrite guard外に置いた。これは設計候補の実現性であり製品実装ではない

- F12: 設計対抗レビュー後、rootも原版pure関数で孤立上位surrogateを確認。debugのsink到達値と未知codeのwithSocketHint戻り値はUTF16[55296]、EPIPEの既知hintでも先頭[55296,32,8212,32]を保持する。これはstring宣言内の入力であり、非整形式を宣言外として除外できない。&strだけのAPIでは表現できない

- F13: D4の借用message案もrootがRust scratchでcompile/実行し、Arc<dyn Logger>のmethodでText/Utf16を受け取れること、孤立unit混合[D800,0041,DC00]の完全保持、raw sliceからCow::Borrowedのunit viewを確認した。sinkは保存時に所有Vecへコピーした。製品コードは未実装

## 影響範囲
既存crates/baseのpure公開機能と追加module/契約、reference専用採取器、README/親T9記録。server/desktop/既存ebcdicへのI/O接続やUI変更は行わない。

## 実現性 / リスク
loggerは共有状態とcallbackの寿命を持つ。factoryをchild生成時に固定すると原版契約を失い、guardを保持してcallbackや旧Arcをdropすると再入deadlockを起こす。bindingsはlive参照と任意値をStringだけへ狭めない表現が必要。keepaliveの非finiteとnullをfixtureで混同しない。device-envのlegacy aliasとcodec canonical aliasを統合しない。

## 実装アンカー
- A1: 原版 `packages/base/src/log.ts`、`packages/server/test/log-independence.test.ts`、`packages/tn5250/test/log-sink-single-instance.test.ts` — 遅延factory/live bindings/no-op/アプリ独立
- A2: 原版 `packages/base/src/device-env.ts`、`test/device-env.test.ts`、ACS CodePage/NVT5250 — 固定表/変種/未知と根拠
- A3: 原版 `packages/base/src/tcp-keepalive.ts`、`test/tcp-keepalive.test.ts` — 既定/数値範囲/優先とmessage
- A4: 原版 `packages/base/src/errors.ts` のsocket helper、`test/socket-error-hint.test.ts` — 説明/未知/付与
- A5: 原版 `packages/base/src/evidence-fonts.ts` — 候補7/stack/既定
- A6: 移行先 `crates/base/src/{lib,errors}.rs`、新規module/tests、既存 `contracts/base` / 新規support契約とoracle — baseは現在runtime依存0、既存契約7

## 実装時の注意
baseのloggerはアプリauditの実体を代替しない。共有cellを各protocolへ複製しない。非finite/undefinedはJSON値へ丸めずtagを使う。device設定とfontは設定値であり実host/実フォント成功の主張にしない。

## designへの申し送り
loggerの共有/live bindings/Drop/再入とthreadの新しいRust契約を明示する。入力のJS宣言外containerやobject identityを値型Rustで再現したとはしない。設計対抗レビューと、callback寿命を扱う構造設計を行う。pure baseのruntime依存0を維持できる候補がある。
