# TN5250 wireの互換範囲

`ts5250-tn5250`はsocketや画面から独立したpure Rust crateです。bytes/GDS、AID、端末・プリンター申告、装置名、startup候補、NVT→WTD、ENV、Telnet交渉と認証待機を提供します。通常直接依存は所有元の`ts5250-base`・`ts5250-ebcdic`とpure Rustの`ryu-js`だけです。serde_json/sha2はdev依存で、通常libraryへNode・JSON・暗号・transportの依存を追加しません。

## 公開APIと所有

| module | 公開する処理 |
|---|---|
| `protocol::bytes` | 借用ByteReader、上限付きByteWriter。u16の部分消費と失敗offsetを保持 |
| `protocol::gds` | parse_record/build_record/build_negative_response、raw flags/予約/extensionの保持 |
| `protocol::constants` / `aid_keys` | protocol/telnet定数、閉じた37キー。header専用3キーはbyte code無し |
| `terminal_type` | ScreenSize、DBCS判定、terminal/printer type、ordered printer_declaration |
| `telnet::device_name` | 明示env/entropyのDeviceNameGeneratorとpure helper |
| `telnet::startup` | CP037 startup候補と29語彙・成功3種。Sessionの採否policyは含まない |
| `telnet::nvt_text` | signed cursorのNVT→WTD。geometryは1..255、失敗時cursor不変 |
| `telnet::options` / `environment` | TelnetOptions/PreparedOptions、ordered ENV plan/応答 |
| `telnet::engine` | TelnetEngine、所有WireEvent、opaque AuthToken |
| `limits` / `model` / `text` | WireLimits/Budget、raw文字・byte・error、Java trim/uppercase/低8bit helper |

API実体は[lib.rs](../../crates/tn5250/src/lib.rs)と各moduleにあります。baseのErrorCode/As400Error、ebcdicのcodecは所有元から直接使い、tn5250から再輸出しません。printer申告にDEVNAMEや認証を足さず、ENV側が必要時に追加します。

文字は`Utf16 = Vec<u16>`です。孤立surrogateも保持し、表示用のlossy変換はcallerが選びます。terminal/device/kbd/custom/associatedと認証USERは全UTF16 unitの低8bit、LegacyCleartext passwordはcodepoint先頭unitの低8bitへ写します（D4/D22）。ENVの00..03 escapeは認証USER/password/seed/substituteに適用し、通常fieldや既に符号化済みのcustom rawへ再適用しません。最後にSBのFFを二重化します。長い装置名数字suffixもtyped入力であり、binary64の+1/ECMAScript書式を維持します。

GDS parseはpayloadと追加headerを借用し、Debugにpayloadを出しません。builderのpayload最大は65,525byte、LL最大65,535。超過はエラーで返します。`RecordOptions::default()`のflag2は0で、`CLIENT_FLAG2=0x80`はcaller用定数です。全送信へ80を付ける規則ではありません。

## 予算と失敗

| WireLimits field | 既定 |
|---|---:|
| max_input_bytes | 1,048,576 |
| max_record_bytes | 65,535 |
| max_subnegotiation_bytes | 65,536 |
| max_auth_stash_bytes | 1,048,576 |
| max_outgoing_bytes | 4,194,304 |
| max_events | 65,536 |
| max_config_raw_bytes | 1,048,576 |
| max_config_text_units | 65,536 |
| max_user_variables | 4,096 |
| max_nvt_output_bytes | 65,525 |

ゼロも有効で、library callerが明示設定できます。input/outgoing/eventsは1call、record/SBは保持中、stashは認証待ち全体、configは全変数のlogical保持量です。IAC/ENV escape後の長さを数え、全sum/productをcheckedで検査します。allocator capacityやcallerが先に作ったVecの物理メモリ上限ではありません。

`WireError`はBase、LimitExceeded、InvalidConfig、Closed、StaleAuthです。codeは順に元base code、ProtocolError、ConfigError、SessionClosed、ProtocolError。入力・record・seed・秘密をDebugへ出しません。feed/正token complete内の致命的失敗は閉鎖・buffer/plan/stash破棄を行い、そのcallの部分イベントを返しません。StaleAuthは現待機を保ち、send_recordの生成拒否は状態不変です。close/send_failedは冪等です。

## 交渉・認証・呼出側の境界

対応optionはBINARY/ECHO/SGA/TERMINAL-TYPE/EOR/NEW-ENVIRON（0/1/3/24/25/39）。local/remoteの各方向を持ち、重複ackを抑止し、DONT/WONTで解除します。BINARYかEORのいずれかが両方向成立するとrecord modeです。未交渉EORはNVTをflushするだけでRecordを作りません。

SB途中のNOP/EOR/SBは継続、AOはSBを破棄、途中option交渉後はSBへ戻ります。通常dataの未知IAC commandは自身だけを消費し、次dataを保ちます。ACSが次dataも捨てた実測に対する情報保持例外です（D2）。真のrecord→NVT下降時は、保持全体が完全GDS列なら各Recordをcontrol応答より前に返し、不完全/不正ならProtocolErrorで閉じます（D6）。

AuthModeの既定はNoneです。Substituteではcrypto・乱数・時計・passwordの所有はcallerに置き、libraryはpasswordを判定後に保持しません。LegacyCleartextは明示拡張で、callback未指定から暗黙に選びません。非ASCII cleartextの実ホスト認証互換は未確認です。USERはJava trim→uppercase後の1..10unit、passwordは既存の末尾space/長さ条件で判定します（D4/D22）。

`feed`は`Send(Bytes)`、`Record(Bytes)`、`NvtText(Bytes)`、`AuthRequest{token,server_seed}`を順に返します。seed不足もAuthRequest(None)にし、callerがReady/Failedと明示client seedを`complete_auth`へ返します。FailedのIBMSUBSPWはVALUE=1を残した空値で、plaintextへfallbackしません（D25）。待機中の受信は累積stashへ置き、completeはIS送出後にstashを再生し、次Authで再び待機できます。

AuthTokenはengine固有identityとgenerationを隠し、clone可能です。別engine・完了済tokenはStaleAuth、閉鎖後はClosedです。tokenをserializeしたりgenerationを書き換えるAPIはありません。timeout/cancelはcallerがFailedかcloseへ変換します。

callerは返ったbatchを順にdispatchし、送信失敗で`send_failed`、切断で`close`を呼び、未処理イベントを破棄します。既に返したowned batchはlibraryが取り消せません。close後に残りのSendやAuthRequestを実行しないことがadapterの契約です。Sendはframeごとに1eventとして予算を数えます。

## 実行例と検証

Rust 1.100.0と取得済み依存crateを使い、リポジトリルートで実行します。exampleはworkspace buildだけでは生成されません。

```sh
cargo build -p ts5250-tn5250 --examples --offline --locked
cargo test -p ts5250-tn5250 --all-targets --offline --locked
cargo clippy -p ts5250-tn5250 --all-targets --offline --locked -- -D warnings
cargo tree -p ts5250-tn5250 --edges normal --offline --locked
```

次を`wire-jobs.json`へ保存すると、6familyを接続なしで試せます。数値配列は文字unit/u8であり、実資格情報は入れません。

```json
{"jobs":[
  {"family":"protocol","op":"build","opcode":0,"data":[]},
  {"family":"device","pattern":[65],"steps":[{"op":"next"},{"op":"current"},{"op":"can_retry"}]},
  {"family":"declaration","ccsid":37,"size":"24x80","transform_to":null},
  {"family":"startup","bytes":[]},
  {"family":"nvt","bytes":[],"cursor":0,"cols":80,"rows":24},
  {"family":"engine","options":{"terminal_type":[84]},"steps":[{"op":"feed","bytes":[65]},{"op":"close"},{"op":"feed","bytes":[]}]}
]}
```

```sh
env PATH=/no-node-runtime ./target/debug/examples/wire_probe < wire-jobs.json
```

stdoutは`results`の6要素です。protocolは`[0,10,18,160,0,0,4,0,0,0]`、deviceは名前`[65]`を2回とcan_retry=false、declarationは6 user_vars、startupはresponse=null、NVTはcursor=0を返します。engineの最初はNvtText `[65]`、close後のfeedは`{"error":{"kind":"closed"}}`です。

probeは検証用の閉じたschemaです。stdinは1MiB、jobs＋device/engine stepsは65,536、全stdoutは8MiB以内。limitsは既定以下への縮小だけを受理します。unknown/missing/type/range/整数域の負零・小数/非finite JSON/余分CLI引数を拒否します。整数tokenは内部AuthRequestの発生順indexで、public AuthTokenのJSON表現ではありません。schemaがtyped libraryの全入力域を表現するとは主張しません。

libraryのtyped ErrはJSON結果のerror objectです。schema・全体予算の拒否はexit1、stdout空、stderr固定`wire_probe: rejected\n`です。全結果成功後だけ1JSONを出し、途中成功を公開しません。

WindowsはWindows用Rust/MSVCで、Linuxとは別にbuildします。PowerShell 5.1でASCIIの上記JSONをファイルに置き、次を実行できます。専用target-dirを使う場合はbuild/test/probeすべて同じ場所へ揃えてください。

```powershell
cargo build -p ts5250-tn5250 --examples --offline --locked
cargo test -p ts5250-tn5250 --all-targets --offline --locked
cargo clippy -p ts5250-tn5250 --all-targets --offline --locked -- -D warnings
cargo tree -p ts5250-tn5250 --edges normal --offline --locked
$probePath = (Resolve-Path .\target\debug\examples\wire_probe.exe).Path
$savedPath = $env:PATH
try {
    $env:PATH = 'C:\no-node-runtime'
    Get-Content -Raw -Encoding UTF8 .\wire-jobs.json | & $probePath
    if ($LASTEXITCODE -ne 0) { throw 'wire_probe_failed' }
} finally {
    $env:PATH = $savedPath
}
```

このPATH変更はPowerShellプロセス内だけで、システム環境を永続変更しません。GUI不要のpure試験です。既存[Windows native起動](windows-native-verification.md)と[SCS native手順](scs-compatibility.md)は別に維持し、GUI probeは直列実行します。

## 確認済みの範囲と残り

[契約baseline](../../contracts/tn5250-wire/README.md)は6,428観測、effective literal比較5,658＋override1、JS-onlyと意図差を分けます。独立6,495case/36,358checkは保存目標の件数で、全件合格数ではありません。[T7/T8検証記録](../../.aidev/works/20261114-native-tn5250-wire/test-result.md)にfamily別の実施と比較投影を記しています。

T8ではLinux/Windowsで全targets74試験とcompiled test binary各10本のNodeなし直接実行に成功しました。黒箱8試験は128 child起動（成功11/固定拒否117）を含みます。出力の事前検査はprivate unitと変異でも確認し、黒箱だけでallocator計測したという主張にはしません。

[匿名実機証拠](../../.aidev/works/20261114-native-tn5250-wire/live-evidence.json)の`t8_rust_replay`は2runとも6chunk/1,017受信byte/2recordで、原版・実ACS・Linux/Windows Rustの8応答122byteがframe順・全byteで一致し、Rustの2recordも原版と一致しました。TCP接続は原版referenceだけが行い、ACS/Rustは同じ受信chunkのpure replayです。先行T1の5chunk観測とは分けます。認証なし・NVT event0・UIなしで、型番/CCSIDはcaller設定条件です。Rustの直接TCP・ログイン・live NVT・host job CCSIDを確認したことにはしません。

画面/datastream適用、完全Session、transport/TLS、trace、PrinterSession、GUI結線、hostserverは未完了です。macOS、実端末入力/IME、印刷/PDF、保存、長時間運転もこのpure wire合格に含みません。子work最終回帰/test/review/deliverと親T10は別の完了判定で、wireだけで全移行を完了扱いにしません。
