# 構造設計: TN5250 wireの所有と接続境界

## アーキテクチャ概要
一つのtn5250 crateがwire状態とpure helperを所有する。referenceは明示実行する観測器、contractsは保存値、normal製品/試験はRustだけ。I/O/時計/entropy/暗号計算は後続のcallerで、libraryのcallbackへ隠さない。design D2〜D7の新しい境界をここで一つの構造へ結ぶ。

```mermaid
flowchart TD
  Host[caller transport] -->|bytes| Engine[TelnetEngine]
  Engine -->|owned ordered events| Dispatch[caller dispatch]
  Dispatch -->|Send bytes| Host
  Dispatch -->|AuthRequest opaque token| Crypto[caller crypto / entropy]
  Crypto -->|Ready or Failed| Engine
  Dispatch -->|Record| Consumer[後続Session / GDS consumer]
  Dispatch -->|NvtText| Nvt[NVT WTD helper]
  Engine --> Env[environment request plan / value evaluation]
  Env --> Device[device-name generator]
  Env --> Declaration[terminal / printer declaration]
  Engine --> Gds[GDS parse: mode下降の完全性検査]
  Nvt --> Model[model / limits / text]
  Gds --> Model
  Device --> Model
  Declaration --> Model
  Env --> Model
  Model --> Base[base errors / shared vocabulary]
  Startup[startup候補 / 名前] --> Ebcdic[ebcdic: CP037 owner]
  Startup --> Model
  Oracle[reference original Node oracle] -.-> Contracts[保存契約 / 独立ACS目標]
  Contracts -.-> Tests[通常Rust tests]
```

図のNVT helperとstartup codecは同crateの別pure機能である。NVTのASCII→EBCDIC95表はACS固有であり、ebcdic37の一般encodeへ置き換えない。通常Runtimeはbase/ebcdicとryu-js=1.0.3（D13）、SCS/hostserver/server/desktopへの逆依存無し。

## コンポーネント / モジュール

| 所有元 | 責務と依存 |
|---|---|
| `src/model.rs` | Utf16/UserVar/WireError/Resource、redacted Bytes/secret-bearing型。baseのErrorCode/As400Errorを利用し複製・再輸出しない |
| `src/limits.rs` | WireLimits、constructor集計、1callのevent/outgoing計数、retained bufferのchecked増分。上限の数値と単位はdesignを正典にする |
| `src/text.rs` | raw UTF16 iterator/slice、Java trim、uppercaseとdevice I-dot、ACSのunit低8bitとLegacyCleartextのcodepoint先頭unit低8bit。孤立unitを修復しない |
| `src/protocol/{mod,bytes,gds,constants}.rs` | 借用reader/checked writer、GDS解析と全header情報、構築/negative、定数。state/socket無し |
| `src/telnet/device_name.rs` | immutable env snapshotとconnection-local naming進捗。entropyはcaller値。nextのpreview状態を出力検査成功後だけcommitし、can_retryの予算拒否もResultで返す。public helperの出所は原版/ACS観測。plain retryのbinary64数値文字列だけ既存固定版ryu-jsへ委ねる |
| `src/terminal_type.rs` / `aid_keys.rs` | codec可否と別のDBCS集合、型番/4宣言、閉じた37キーと直接34code。UserVarはmodelを使う |
| `src/telnet/{nvt_text,startup}.rs` | signed cursor/WTDの事前計算と生成、CP037起動候補/語彙。Sessionごとのstartup採用は持たない |
| `src/telnet/environment.rs` | SENDの順序を表すrequest plan、seed抽出と8byte skip、名前一致、table descriptorsと必要時だけの値評価。device generator/typed optionsを参照 |
| `src/telnet/options.rs` | TelnetOptions/AuthModeとvalidation/preparation。secretをDebugへ出さず、Substituteのpasswordは判定後保持しない |
| `src/telnet/engine.rs` | 全receive state、6optionの両方向合意、record/SB/stash/auth待機、token、feed/complete/send/closeとowned event。GDS完全性検査は既存gdsを呼び二重実装しない |
| `src/telnet/mod.rs` / `src/lib.rs` | このcrateの公開入口。own実装の型だけを公開し、base/ebcdicを別名の袋として再輸出しない |
| `reference/tn5250-wire-oracle` / `contracts/tn5250-wire` | 明示採取とraw tagged保存、scope/出所。normal code/testsから原版やNodeを実行しない |
| `tests/{protocol,device,environment,telnet,...}_contracts.rs` | 保存値再生とACS/安全境界の独立目標、全cut/最大長/close/token/Debug/変異。既存libraryの試験も維持 |
| `examples/wire_probe.rs` | bounded JSON操作をRust APIへ写す検証専用入口。serde_jsonはdev依存、実network/ファイル/clock/secret envを読まない |

options/engineの追加fileはdesignの状態機械を分離するためで、他のmoduleへ副作用を移すものではない。各taskの対象アンカーへ明記し、codingで暗黙に探索させない。

## インターフェース / データモデル
- `WireEvent`はlibrary外へ所有を渡す。RecordとNvtTextのbyteは別イベントで、Sendのdebug/serializeは自動ログにしない。正常APIにJSONを要求しない
- `AuthToken`はprivateなengineのArc identity+generation。tokenはengine自体/秘密の所有権を持たず、cycleを作らない。別engineへの取り違えと二重完了を独立試験する。generation枯渇はsecretを含まないProtocolErrorとして閉じる
- `PreparedOptions`はconfig総unit/raw byte/件数を受理前に確認し、必要な正規化後も再確認する。UserVarのraw/value両方を数える。callerのVec初期確保を防いだとはしない
- `EnvPlan`は受信SBの所有byteと要求のrange/kindを保持し、値は含めない。`VarDescriptor`はDevice/Kbd/CodePage/CharSet/Custom(index)/Substitute/Seed/Confirm/Associatedなどの参照で、**問い合わせた時だけ**valueを生成する。auth計算前にDEVNAMEを先行採番しない
- `PendingAuth`はplan/tokenだけを持つ。completeのauth byteはresponseを生成するそのcallだけで使う。Failedのseedもcaller値で、crypto/OS RNGへlibraryから触れない
- record/SB/stashはconnection-local、call event/outgoing予算はfeed/completeごと、configはinstance受理時、NVT cursor/outputはhelper呼出ごと。record/SB limitとstash limitをFFや別feedで無料に戻さない
- GDSはborrowed payload/extension、startupはowned raw UTF16。NVTは同じwalkerのcount pass→emit passでbyte規則を共有し、失敗前のcursorを保つ。byte readerのu16 partial消費はこの原子性とは別の原版契約

## 処理フロー / シーケンス

```mermaid
sequenceDiagram
  participant C as caller
  participant W as wire engine
  participant A as crypto/entropy owner
  C->>W: feed(SEND + later bytes)
  W->>W: plan + token, stash remaining
  W-->>C: AuthRequest(token, seed or None)
  C->>A: compute or prepare failure seed
  A-->>C: Ready / Failed
  C->>W: complete_auth(token, outcome)
  W->>W: token検査、IS生成、stash再生
  W-->>C: Send(IS), later ordered events
  Note over C,W: close/send失敗後は既返batchの残りもcallerが捨てる
```

### 通常feedとmode下降
入力長を先に検査し、現在stateでbyteを処理する。外部callbackを呼ばず、1call内eventへ順に積む。NVTのflush単位はdesignの通り。option処理は前後のduplex modeを判定する。

record→NVTでpending byteがある場合は、byte全体をLLで区切り各frameをgds::parse_recordへ借用で検査する。全列が完全なら各Recordをcontrol返信より前へ置き空にする。途中/不正はcall全体をErrにしてClosed、送信予定/record予定もcallerへ返さない。byte Aを次の再合意recordへ残さない。もう一方のprotocolが成立していればmode下降ではない。新規処理順の独立目標と、ACSがBを失った実測を混同しない。

### close・失敗とdispatch
close/send_failedはreceiver/SB/plan/stash/待機を解放しClosed。以後の操作はClosed、event無し。StaleAuthは現待機を保持する。純粋なsend_recordの生成拒否はengineを変えず、実際のtransport送信失敗だけcallerがsend_failedで伝える。

callerは返されたeventを順に扱い、処理中のclose/failureで残batchを破棄する。Record callbackが閉じた後のSendやAuthRequestも処理しない。既に返したowned batchをengineが撤回する仕組みは作らず、この制約を後続Session/transportとexampleへ明示する。

### referenceと独立目標
原版採取はmoduleごとのpure入口と自作FakeTransport logを用いる。非同期Promise/entropyは合成で固定し、戻り値のserializer failureは原版例外にしない。original_replayは正常typed投影、intentional_correctionは旧値も保持、js_observationは型外/関数戻り/prototype/callback/live参照を保存する。

ACS観測はrootの保存値/自作probeを根拠にし、option/state IDsはRustの実装番号として写さず、対応するwire/成立を検証する。resource/close/token/mode-errorの安全目標は設計由来と明記する。新たなACS照合はrootが行い、独立点検agentへ一次資料を読ませない。

## 設計判断
- D2/D6の観測差を`mode`/`SB`/`GDS`のownerへ集約する。各consumerへsticky特例やheader再解析を散らさない
- callback traitを製品へ直訳する案は退ける。owned eventと明示完了で安全な状態を確定し、将来のasync runtimeをcallerの選択にする
- entropyはDeviceNameEnvの値とAuthOutcomeのseedで注入する。defaultの弱い乱数やclock依存をpure層へ持たせない。複数=にentropy無しは明示config拒否
- LegacyCleartextは名前を明示した原版拡張で、通常ACS/Unicode認証成功とはしない。default None/通常Substituteという境界を保つ
- borrowed GDSとowned eventを分ける。GDSはcallerのbyteを検査し、recordの保存期間はeventの所有で決まる。旧JSのmutable view identityはFFIの宿題へ残す
- factory/型/codec/loggerの所有は既存base/ebcdicを使う。tn5250から他packageを再輸出しない。pure wireにはSCSをまだ追加せず、後続PrinterSessionで必要になった時に依存を追加する

## tasksへの申し送り
- serialの一つのworkとする。同じmodel/contractを使うので現段階でsubtask splitしない。1taskごとに適切な試験/独立taskcheck/strict verify/local commitが成功してから次へ進む
- 順序は保存契約/独立目標→crateと共通model/limits/text→bytes/GDS/定数/AID→装置/申告→startup/NVT→environment/auth準備→engine→検証example/Nodeなし/実機→docs/親同期→最終test。testだけの最後はtaskcheck分母にしない
- 各taskの公開面と共有model変更を明示し、全task後にcrossを1回行う。失敗/修正があれば記録と有限回数を守る。最終reviewは別工程で全AC/価値/規約を確認する
- JSON probeは1MiB+1でstdinを読み、操作は最大65536、outputは8MiBまで。operationはprotocol/device/declaration/startup/nvt/engineだけに閉じ、unknown property/type/number範囲を拒否する。engine操作はfeed/send_record/complete_auth/close/send_failed。tokenは試験内で採番した要求indexへ写し、本物のopaque tokenを内部に保持する
- probeは全job出力予算をserialization前にも検査し、巨大JSON Valueを先に全trace分ためない。成功時は1件のJSON結果だけをstdoutへ出し、失敗時は固定の内容なしメッセージだけをstderrへ出して非zeroで終了する。失敗時の部分stdoutは返さない（D28）。実機をpipeで通すときはoutside wrapperが結果をmemory比較し、本文をログへ表示/保存しない
- 新GUIは無いので既存smokeCommands2本と両Windows wrapperを回帰に使う。probeの明示起動/異常/決定性と全compiled試験をNodeなしPATHで追加確認する。examplesのbuild前提を維持する
- mutationはlimit・token identity・closed/stash・mode下降・SB継続・ENV seed/prefix/provider・NVT signed/byte生成・GDS長さ/失敗offset等の意味を壊してassert失敗を確認し、sourceをbyte復旧してから進む
- 親T10にこのsliceを追加し、完了しても画面/Session/transport/trace/最終UIを残す。現実の既存spoolやプリンター資産に触れず、実機は認証無し表示交渉の匿名数値だけを2回比較する
