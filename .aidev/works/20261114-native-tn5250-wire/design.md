# 仕様: TN5250 wireのpure Rust境界

## 概要
新しい`ts5250-tn5250`にGDS/bytes/語彙・装置名・申告・起動応答/NVTとtelnet engineをまとめる。完成時の通常依存はbase/ebcdicと既存固定版ryu-js（原版の数値suffix書式、D13）。T2の基盤時点はbaseのみで、ryu-jsはT4、ebcdicはT5の実consumerと同時に追加する（D16）。受信はowned event列、認証はopaque token付き要求/完了で表現する。socket・TLS・時計・entropyの生成・代替パスワード計算はcallerが所有する。原版の互換契約とACS/安全性による意図した差は別保存する。

## 設計方針
- 原版のTransport trait/Promiseを直訳せず、pure state machineの処理完了後にcallerがeventを順に扱う。外部codeを内部lock/可変borrow中に呼ばず、async runtimeを必須にしない（D3）
- 交渉とSBはACSの独立観測を採用する。原版の片方向/sticky/重複・未交渉EOR特例を撤回。GA/未知command後のdata欠落は測定済み情報損失として合わせない（D2）
- 文字はraw UTF16、byte列はu8、codepage/charset/CCSIDはu32、cursorはsigned整数。JSの任意number/container/prototypeとlive参照/callbackの同一表現は親T13へ残す
- 認証無しを既定とし、SubstituteとLegacyCleartextを明示する。crypto計算は前者のcallerが持つ。cleartextをcallback不在による暗黙defaultへしない（D4）

## 対象範囲
- `crates/tn5250/{Cargo.toml,src/lib.rs,src/model.rs,src/limits.rs,src/text.rs}`、`src/protocol/{mod,bytes,gds,constants}.rs`、`src/telnet/{mod,device_name,environment,nvt_text,startup}.rs`、`src/{terminal_type,aid_keys}.rs`
- `contracts/tn5250-wire`、`reference/tn5250-wire-oracle`、crateのtests/supportと`examples/wire_probe.rs`、Cargo member/lock、互換文書/親T10進捗
- transport、完全Session/画面/WTD適用/trace/画面HTML/hostserverを追加せず、このsliceだけで親T10を閉じない

## 依拠する既存の事実
- research F1/F2/F7、原版telnet.ts::feed/handleIac/handleOptNeg/handleSubnegotiation/answerEnvSend、transport/types.ts。原版の新実行結果はoriginal-boundary-observations.json
- research F3/F4、ACS Telnet::receive/reset/negotiateとNVT5250::process_outbound、acs-option/frame-observations。F5/F6のNVT3072入力/装置名12系列、F7のprinter4組、F9の実機2回は別採取で確認済み
- research F8、原版bytes/gds/constants、terminal-type/aid-keys、startup-record/codes、ACS DS5250::sendAll/sendAid/processStartUpConfirmation/extractNameFromStartUpConfirmationRecord。srcとtestの詳細アンカーはresearch-support/telnet
- research F10、既存base::errors/log/whitespaceとebcdicのcodec、Cargo workspace、reference採取器と既存両native smoke。SCSを含む最終回帰はnative-scs/test-result.md

## インターフェース / データ構造

### 文字・byte・エラーと予算
`Utf16=Vec<u16>`。孤立surrogateを暗黙にUSVへ直さない。公開text helperはJava trim、unit slice/JS型外の分類、codepoint反復、Unicode uppercase（surrogateは保持）と低8bit化を所有する。装置名はuppercase後にU+0130をIへ写す。全Unicodeの旧runtime間case表一致は主張せず、fixtureに含むASCII/日本語・Latin/補助面/孤立unitの意味を固定し、差が出れば独立記録する。

共通error codeはbase::ErrorCode/As400Errorから取り、tn5250から再輸出しない。`WireError`は`Base(As400Error)`、`LimitExceeded {resource,limit}`、`InvalidConfig {field:&'static str}`、`Closed`、`StaleAuth`を持ち、code()/Display/sourceを提供する。GDS/readerは原版PROTOCOL_ERRORの文言/優先/消費済offsetを保持する。limitはProtocolError、configはConfigError、closedはSessionClosedに対応。message/Debugへ秘密値・実record・入力名を挿入しない。

`WireLimits`は次を既定にする。ゼロも有効、callerは明示設定可能。logical byte/unit/record数を数え、allocatorのcapacityそのものの上限とは主張しない。

| field | 既定 | 単位 / reset |
|---|---:|---|
| max_input_bytes | 1048576 | 1feedの借用input。completeのstash再生も同じ処理callに含める |
| max_record_bytes | 65535 | 保持中の1record、EOR後reset。GDS builderの固定最大も65535 |
| max_subnegotiation_bytes | 65536 | 保持中SB/認証待ちrequest。完了後reset |
| max_auth_stash_bytes | 1048576 | 認証待ちの累積未処理受信。別feedで無料へ戻さない |
| max_outgoing_bytes | 4194304 | 1feed/complete/send_recordの送出byte累積。IAC/env escape後 |
| max_events | 65536 | 1feed/completeのevent累積。空record/認証要求も1件 |
| max_config_raw_bytes | 1048576 | 全UserVar.rawの保持byte合計。constructorで受理前に検査 |
| max_config_text_units | 65536 | options/装置env/変数のUTF16合計。uppercase展開後も検査 |
| max_user_variables | 4096 | userVarsの件数 |
| max_nvt_output_bytes | 65525 | 1回のNVT WTD合成payload。inputはmax_input_bytesでも検査 |

全sum/product/escape増分をchecked算術で、clone/確保/展開loop前に検査する。設定のraw/value両方がある場合は両方の保持量を数え、非要求の変数もconstructorの総量へ含める。callerが既に作ったVecの初期確保をlibraryが防げるとはしない。受信上限/encoding失敗はengineをClosedへし受信/SB/stash/認証待ちを解放、Errのみ返してそのcallの部分event列を成功として返さない。正常に先行callから返したeventはcaller所有であり取り消さない。constructor/pure GDS/NVTの失敗はengine外で、NVT cursorは失敗前の値を保つ。payload65525超のGDS生成はLLへ巻かずtyped limit errorとする。

### bytes/GDSと語彙
`ByteReader<'a>::new(&'a[u8])`、offset/remaining/peek/peek_at/peek_up_to/u8/u16/bytes/skip。slice戻りはborrow、peek系は非進行、u16は1byte残りなら最初を消費して失敗する。bytes不足は非進行、peek_up_toは最大残量、巨大aheadはcheckedでEOFへする。

`ByteWriter::new()/with_limit(usize)`、u8(u8)/u16(u16)/bytes(&[u8])/len/into_bytesを提供し、増分を確保前に検査する。通常既定最大65535。JS numberの範囲外/bitwise変換は保存観測へ分け、Rust型へ黙ってcastしない。

`parse_record(&[u8])->Result<ParsedRecord<'_>,WireError>`。legacyのopcode/5flags/dataを保ち、追加のraw_flag1/flag2/reserved/extensionも借用headerとして残す（ACSがflag2を解釈するため）。rootのlegacy比較では追加fieldを別投影にする。`build_record(opcode:u8,data:&[u8],options:RecordOptions)`、`RecordOptions::default()`は全flags=false/flag2=0、予約0・可変header長4。`CLIENT_FLAG2=0x80`はcaller用定数。negativeはopcode0/ERR/flag2=0/sense:u32 BE4byte。raw headerにsecretは無いがParsedRecordのDebugはdata内容を表示しない。

protocol/telnet定数は原版の全export値を保存する。control-data/attribute helperはu8のtyped域で原版と比較。`AidKey`は37個の閉じたenum、parse/as_str/aid_code_of/aid_key_for_code。header専用3キーはcode None。`ScreenSize`は24x80/27x132、terminal_type_for/is_dbcs_ccsid/printer_terminal_type_forを提供する。DBCS集合6個はcodec可否と統合しない。

`printer_declaration(ccsid:u32,transform_to:Option<&[u16]>,limits:&WireLimits)->Result<PrinterDeclaration,WireError>`は端末名とordered Vec<UserVar>。Some(empty)はHPTあり。modelはunderscore前まで、生tray ESC+NUL、値無しIBMFORMFEED、SBCSだけASCII899、既定queue/font/bufferを保持。UserVarはname:Utf16/value:Option<Utf16>/raw:Option<Vec<u8>>、raw優先・欠落と空を区別する。DEVNAMEと認証はこの関数で足さない。入力と生成表の文字/raw/件数合計を確保前に検査する（D18）。

### 装置名 / NVT / startup
`DeviceNameEnv`はowned snapshotのprinter/session/computer/user/start_indexと`collision_random:Option<f64>`。start_indexは0..9、randomは0以上1未満のfinite。2個以上の=ではcallerがentropyを供給し、欠落はconfig error。1個ならdefault0、Math.randomをlibraryへ持ち込まない。

`DeviceNameGenerator::new(pattern:Utf16,env:DeviceNameEnv,retry_plain:bool,limits)`、currentは借用getter、can_retryはResult<bool>、nextはResult<Utf16>。次名の拒否では採番/枯渇/lastを変更しない（D18）。constructorは入力全文を先行検査し、実保持pattern/env/派生sessionと現在のlast（next成功時は新lastへ置換）のlogical unit合計も制限する（D19）。破棄済session全文は保持合計へ二重加算しない。session先頭2unitはconstructor時、plain retry5回はcan_retryの制御情報としてnextと区別。初回seed/低位桁先行/枯渇/missing env/uppercase非切詰めを保存する。負roomはACSで例外を実測した不正patternなのでInvalidConfigとする。JSのenv live変更/乱数callbackの例外/宣言外numberは同一APIとせず保存観測へ残す。symbol判定/upper/nextPlainのpure helperも提供する。nextPlainの数字suffixは原版のbinary64変換・+1・ECMAScript数値書式と桁幅padを維持する（D13）。10unit超もtyped文字列であり整数任意精度への置換やJS-onlyへの分類で回避しない。upper/nextPlainはlimitsを受けて入力・結果unit数を確保前に検査し、Resultを返す。

`NvtCursor { pos:i32 }`、`nvt_text_to_wtd(input,&mut cursor,cols:u16,rows:u16,limits)->Result<Vec<u8>>`。cols/rowsは1..255、signed剰余/除算はJavaと同じ。ASCII固定95表、制御/行空白/先頭/末尾のbyteを保持。出力量と新cursorを先行計算してからmaterializeし、失敗時にcursorを更新しない。WTDを画面へ適用する層は作らない。

`parse_startup_response(&[u8])->Option<StartupResponse>`はCP037、code形、full namesの条件とraw末尾trimを保持。code/system/deviceはUtf16。meaning/known/success/known_codesの語彙はcodec無しmoduleを所有元とし、辞書29件/成功3とJS列挙順を保つ。prototype継承名はknown false/unknown meaningとし、原版のfunction戻り等はJS observationへ分離する。display/printerの採用policyは持たない。

### TelnetOptions / engine / event
`TelnetOptions::new(terminal_type:Utf16)`にdevice_name/env/retry、kbd_type:Option<Utf16>、code_page/char_set:Option<u32>、user_vars、send_conf_rec:bool（既定true）、associated_printer:Option<Utf16>、`AuthMode`（既定None）を持つ。外部env/secret/fileをlibraryが読み込まない。

`AuthMode::{None,Substitute{user:Utf16,password:Utf16},LegacyCleartext{user:Utf16,password:Utf16}}`。両authのUSERはJava trim→uppercase後に1..10unitで有効性を判定する（ACS実測によるD22補正）。内部spaceは除かない。passwordは末尾ASCII spaceだけを落とした値が空でないことと、Java trim長128unit以下という原版条件を使う。不正/空のbypassはNoAuthへしUSERも送らない。Substituteではpasswordを有効性判定後engineに保持せず、crypto callerは自分のpasswordを所有する。LegacyCleartextだけ元passwordを保持し、末尾ASCII spaceだけ落とし、原版codepoint先頭unitの低8bit化を明示拡張として維持する（D4）。ただしescapeは低8bit化後に行い、旧原版が高unitの00/FF aliasをescapeしなかった欠陥は合わせない（D22）。USERは両authとも全UTF16unit低8bit＋ENV escapeを使う。通常userVars/terminal/deviceはACSのUTF16 unit低8bitで送り、原版が補助文字の後半を落とす差は意図した修正へ記録する。関連printerは既に原版も全unit低8bitである。SECRET型/options/byte eventのDebugは値をredactする。

`TelnetEngine::new(options,limits)->Result<Self>`、`feed(&mut self,&[u8])->Result<Vec<WireEvent>>`、`send_record(&self,&[u8])->Result<Vec<u8>>`、`complete_auth(&mut self,AuthToken,AuthOutcome)->Result<Vec<WireEvent>>`、close()/send_failed()/is_closed()/device_name()/can_retry_device_name()。device_nameは生成済みlast、未生成なら設定済みpatternを返す（D26）。下位PreparedOptionsのlast-only getterとは区別する。send_failedとcloseはidempotentで全受信buffer/待機を閉じる。closedへのfeed/send/completeはClosed、event無し。

`WireEvent::{Send(Bytes),Record(Bytes),NvtText(Bytes),AuthRequest{token,server_seed:Option<[u8;8]>}}`。Bytesはowned Vec<u8>でas_slice/into_vec、Debugは長さだけ。eventも内容をredactし、通常libraryからlogを出さない。record/NVTは元byteをcopy/ownedとして渡し、caller inputの後変更で変わらない。

`AuthToken`はprivateなengine固有`Arc<()>` identityと単調generation:u64。clone可、同一engine/現待機だけ一致。別engineや完了済tokenはStaleAuthで現待機を変更しない。generation overflowはtyped failureで閉じる。drop/close後の遅延tokenが別engineへ作用しない。JSON token/TS adapterは親T13へ残す。

`AuthOutcome::{Ready{client_seed:[u8;8],substitute:Vec<u8>},Failed{client_seed:[u8;8]}}`。実時計/暗号乱数はcallerが用意し、failureでもplaintextへfallbackしない。FailedのIBMSUBSPWは既知rowのVALUE=1を残し値だけ空にする（D25）。opaque substituteは空も含むbyte列としてwire budget内で扱い、暗号形式/長さの可否は計算ownerが決める。seed無しのSENDもAuthRequest(None)としてcallerへ渡し、Failedのseedを明示取得する。待機中は同feed tail/別feedをstash、completeはISを先にeventへ置いてからstashを再生し、次の認証が出れば再び待つ。timeout/cancel/crypto同期throwはcallerがFailedかcloseで明示処理する。

## 振る舞いの詳細
- optionは各方向のacceptを持ち、支持する0/1/3/24/25/39をD2の規則で応答する。重複DO/WILLへ重複返信しない。DONT/WONTでその方向を解除し、BINARY/EORのいずれかが両方向成立した時だけrecord。unsupportedはDO→WONT/WILL→DONT、拒否への拒否は出さない。初期のSGAの内部state番号は公開せず、ACS表のwire/モードを比較する
- receive stateはData/Iac/Option/Sb/SbIac/SbOptionを持つ。IAC IACはFF、SB IAC SEで完了、SB内NOP/EOR/SBは継続、SB途中のoptionを処理後SBへ戻る。AOは無操作でDataへ戻る。未知単独IACは自身だけ消費して次のdataを保つ（D2例外）。EOF/closeで未完dataを完成recordとして返さない
- NVTはfeed末尾Data/IacとIAC command直前にnonemptyだけ通知。未交渉EORは既存NVTをNVTとして出し、Recordを発生させない。record modeのEORは空でもRecord。record→NVTへ本当に遷移する場合、保持中recordが空ならそのまま進む。保持byteがある場合は先頭からLLで区切れる完全GDS列かを全体検証し、全列が完全ならcontrol返信の前に各Recordを順にeventへ置いてbufferを空にする（EOR無しでもACSのDSが完全GDSを適用することに対応）。途中header/payload/不正GDSが残ればProtocolErrorでengineを閉じ、そのcallの部分eventを返さない。別のBINARY/EORがまだ両方向成立していればmodeは変わらず通常のEORを待つ。NVTへ移した後のEORはRecordを出さず、再合意後のdataへ古いbyteを混ぜない。外部replayのknown-state設定はこのengineへ推測で足さない
- NEW-ENVIRONは要求順で返す。表はDEVNAME→明示kbd/cp/charset→userVars→有効authのSUBSPW/SEED→CONF→ASSOCPRT。全表要求/単名要求時だけproviderを評価し、DEVNAMEの評価回数がnext回数になる。USERはVAR、他はUSERVAR、未知名は名前だけ、値が空でもVALUE印は付く
- rawと通常fieldのlow byte化はENV_ESCAPEとは別。認証user/pw/seed/substituteには00..03のESC、最後のTelnet SBにFF二重化。associatedPrinter/raw値の既存explicit ESCを再加工しない。通常の変数は完全名で照合し、ACSがDEVNAME_EXTRA等のsuffixを捨てる挙動には合わせない（独立prefix実測）。server seedはUSERVAR IBMRSEED後8byte、VALUE印無し。seed区間はまとめて飛ばし、ACSが00/03を変数として再読して壊す挙動は原版の情報保持策を継続（source/F7を独立caseで確認する）
- feedは外部callbackを呼ばず全eventを順に返す。callerはeventを順にdispatchし、close/send failureで未処理eventを捨てる。**既に返したbatchは取り消せない**ので、callerは閉じた後にそのbatchの残りを送らず、認証も始めない。後続adapter/実socketへこの規則を引き継ぐ。wire exampleでこのdispatchを実演する

## 契約の保存と検証
原版oracleは全pure入口とFakeTransportのordered logを合成入力で採る。src/dist/declaration/packageの指紋/commit/runtimeとtagged UTF16/f64/undefined/optionalを保存。採取は明示CLI、原版外の未作成先、環境限定、pure機能だけ。2回の新規採取とroot独立再採取で全byte比較。乱数/Promise完了は合成sourceで固定し、serializer失敗を原版例外へ誤分類しない。

scopeはoriginal_replay / intentional_correction / js_observation。凍結後に新事実で分類を改める場合は元snapshot/旧値を維持し、scope-overrides.jsonで明示する（D23）。通常typedと、原版のbyte mask範囲外/未知prototype/任意container/JS callback・live参照の観測を分ける。原版goldenだけをRustの正解にしない。ACS観測の数値からD2/SB/mode/UTF16/ENV prefixとseed等の独立目標、資源/close/token/atomicityの独立目標を別保存する。旧modeに依存するケースは、prefixを正しく両方向合意した不変ケースと片方向差のケースを明確に分ける。

原版Promiseのresolve/reject直後getterはmicrotask前なのでdriverがそのcaller観測点を明示し、Rust complete_auth後状態も別途直接検査する（D27）。transport-close logもcaller操作であり製品WireEventではない。

独立goalの一部が束ねた隣接Sendは比較時だけcoalesceする（D26）。原版logのframe比較と、製品が実際に返すevent件数/予算の直接assertには適用しない。

全256byte/option/AID、全単一cut・byte-by-byte、各途中EOF、重複/解除/SB中交渉、各auth成功/失敗/seed不足/連続要求・close・別engine token、provider回数、GDS各truncation/全flags/最大長、装置記号/周回/Unicode、NVT全byte/cursor、startup全code/名前境界を試験する。mode境界は空buffer/完全GDS/途中header・payload/複数完全GDS/後続再合意/もう一方が成立継続を全cutで固定し、raw設定は各rawが小さい総和超過/非要求/value併存/ちょうどと1超過を固定する。確保前限界はsource mutationで検出し、復旧して既存base/EBCDIC/SCSと両OS全体を実行する。

`examples/wire_probe`は試験用の明示的JSON stdin/outモデルで、通常製品の新server APIではない。入力schema/最大size/操作数を閉じ、合成record以外をログへ流さず、compiled probeと全compiled試験をNodeなしPATHで確認する。実機probeはoutside repoで既存reference transportが受信したchunkをmemory/pipeで原版/ACS/Rustへ渡し、観測数と一致結果だけを残す。ログイン/host資産の明示作成/変更は行わない。既存smokeCommandsの両nativeを維持し、pure入口追加はJSON probeとcompiled試験で起動確認し、新GUIが無いのでnative smokeへ別GUIを増やさない。

## ドメイン固有の考慮
ACSの独占表現を写さず、数値/手順だけから書く。上流/各task/横断を独立点検し、設計は対抗レビューへ出す。実credentials/host本文/識別子やIBM source/class/jarは追跡しない。Nodeはreferenceだけで、通常Rust build/test/productは呼ばない。Windows必須、macOS/実印刷/IMEとfullSession/hostserver/認可/FFIをこのsliceの完了に混ぜない。

## エラー処理 / 異常系
GDS/readerの既存ProtocolErrorは優先/文言を保持。新size/geometry/entropy/不正pattern/token/closedはtyped error、secretをechoしない。authFailedはVALUE印付き空値SUBSPWと明示seed、plaintext fallback無し。feed中のsize/encoding/mode境界のProtocolError、および正しいtokenのcomplete再生中の同じerrorは致命的で、call中の部分成功を返さずengineをClosedへする。constructor/pure関数/send_recordの生成拒否は状態を変更しない。StaleAuthは現待機・stashを保持し、Closedへの操作も既存Closedを保持する。callerの実送信失敗はsend_failedで明示的に閉じ、timeout/cancelはcloseかAuthOutcome::Failedのどちらかをcallerが選ぶ。受信またはcompleteの致命的失敗ではcallerも通信路を閉じる。startupの非候補はNoneであり勝手に全GDSを拒否しない。

## 受け入れ基準との対応
- AC1: research F1〜F4/F7の原版ordered log/全cutと、独立ACS option/frame/modeの合成入力でstate・順序・閉じ方を検証
- AC2: F6/F7のdevice/4宣言/ENV要求・byte・認証の固定値と失敗/close/tokenを比較し、D2/D3/D4の差を明示
- AC3: F5/F8のNVT全byteとsigned cursor、GDS/byteのtruncation/最大長、AID全256、startup全code/境界の出所付き入力を使う
- AC4: F2の実測反例とF4/F10の資源unknownから独立limit/closed/stale token/取消/先行検査・cursor atomicityの期待値を作る
- AC5: F10の既存採取方式/所有元を使い、保存fixture/指紋/2回採取と全compiled試験/JSON probeをNodeなしで実行
- AC6: F9の同じ安全な実機系列を凍結後に原版/ACS/Rustで再比較し、A8の両OS build/全体試験/既存nativeを実行。親T10のsliceと残件を同期

検証専用serde_jsonはfloat_roundtripを有効にし、保存されたfinite binary64入力を読み取り時に丸め変えない。原版tagのbit列と独立目標の小数はどちらも同じ値を再生する（D21）
