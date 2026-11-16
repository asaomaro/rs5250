# TN5250のnative wire API

`ts5250-tn5250`のwire層はsocket・画面から独立したpure処理です。同crateの[表示適用](native-display-datastream.md)と[論理入力/完全READ](native-display-input.md)は別ownerです。通常直接依存はbase/ebcdicだけ、serde/serde_json/sha2は検証用dev依存です。旧Node API・保存形式への互換受付はありません。[公開入口](../../crates/tn5250/src/lib.rs)と[現在の検証記録](../../.aidev/works/20261115-native-fresh-install/task-results.md)を参照してください。

| module | 責務 |
|---|---|
| protocol::bytes / gds | 借用reader・checked writer、GDS parse/build/negative、raw flags/予約/extension |
| protocol::constants / aid_keys | 実protocol定数、37キー（header専用3キーはbyte code無し） |
| terminal_type | 24x80/27x132、端末/プリンター型番、ordered printer申告 |
| telnet::device_name | 明示env/entropyの装置採番。固定名へsuffixを付けない |
| telnet::startup / nvt_text | CP037起動候補、signed cursorのNVT→WTD |
| telnet::options / environment / engine | 設定検証、要求順ENV、交渉、owned eventと認証待機 |

`Utf16=Vec<u16>`は必要なwire文字の表現です。通常fieldとUSERを全unit低8bitへ写し、認証USER/seed/substituteのENV escapeと最終SBのFF二重化を分けます。base/ebcdicの所有型をTN経由で再輸出しません。

`DeviceNameGenerator::new(pattern,env,limits)`は特殊記号による採番を提供し、entropyはcaller値です。`next()`はResult、`can_retry()`とengineの`can_retry_device_name()`はboolです。固定名は繰り返しても同じ申告、生成前のcurrent/device_nameはNoneです。plain suffix retry、旧retry option、JS数値書式の再現は撤去済みです。

`ByteReader::u16`は2byte不足ならoffsetを変更しません。GDS payload最大65,525byte、LL最大65,535です。既定flag2は0で、`CLIENT_FLAG2=0x80`はcallerが明示する定数です。NVT geometryは1..255、生成拒否でcursorを変更しません。

## 交渉・認証・寿命

対応optionは0/1/3/24/25/39。BINARYかEORのいずれかが両方向成立するとrecord modeです。未交渉EORはNVTをflushするだけです。真のrecord→NVT下降では完全GDS列を順に返し、不完全/不正なら閉じてそのcallの部分eventを返しません。

`AuthMode`は既定Noneと明示Substituteです。crypto・乱数・時計・passwordの所有はcallerで、engineは判定後のpasswordを保持しません。USERはJava trim→uppercase後1..10unit、passwordは末尾ASCII space除去後の非emptyとJava trim長128unit以下で判定します。不適格ならNoAuthです。ACSにcleartext機能が無いという主張ではなく、このAPIの採用範囲です。

表示/input層の `Effect::SendRecord` は完全logical GDSで、wireの `send_record` へ渡してIAC/EORを一度だけ生成します。入力/READ serializerへTelnet escapeを重複実装しません。実送信・送信失敗時のclose・Session dispatchはcaller側の責務です。

`feed`は`Send/Record/NvtText/AuthRequest`を順に返します。認証不足seedもAuthRequest(None)とし、callerがReady/Failedとclient seedを`complete_auth`へ明示します。FailedのIBMSUBSPWはVALUE印を持つ空値で、plaintext fallbackはありません。待機受信はstashへ累積し、completeはISの後にstashを再生します。

AuthTokenはopaqueでengine identity/generationを公開しません。別engine・完了済tokenはStaleAuthで現待機を保持し、close後はClosedです。callerはbatchを順にdispatchし、close/実送信失敗後は残りを破棄します。実送信失敗は`send_failed()`で伝えます。既に返したowned batchはengineから取り消せません。

## 予算

WireLimitsの既定はinput1,048,576、record65,535、SB65,536、stash1,048,576、outgoing4,194,304、events65,536、config raw1,048,576、config text65,536、variables4,096、NVT output65,525です。byte/unit/件数を区別し、escape後をchecked計数します。ゼロも有効です。

input/outgoing/eventsは1call、record/SBは保持中、stashは認証待ち全体、configは全変数の保持量です。feed/正token completeの致命的失敗はClosedへし部分成功を返しません。send_recordの生成拒否は状態不変です。Debugへrecord/seed/秘密を出しません。

## buildと検証入口

```sh
cargo build -p ts5250-tn5250 --examples --offline --locked
cargo test -p ts5250-tn5250 --all-targets --offline --locked
cargo clippy -p ts5250-tn5250 --all-targets --offline --locked -- -D warnings
```

wire_probe/display_probe exampleはworkspace buildだけでは生成されません。WindowsはWindows用MSVC成果物を同じtarget-dirへ事前buildします。

次の合成JSONを`wire-jobs.json`へ保存すれば、接続なしで試せます。

```json
{"jobs":[{"family":"engine","options":{"terminal_type":[84],"device_name":[65]},"steps":[{"op":"feed","bytes":[]},{"op":"close"},{"op":"feed","bytes":[]}]}]}
```

```sh
env PATH=/no-node-runtime ./target/debug/examples/wire_probe < wire-jobs.json
```

最初のdevice_nameはnull、最後のfeedはtyped closed結果です。probeはprotocol/device/declaration/startup/nvt/engineだけの検証schemaで、stdin1MiB・jobs＋steps65,536・stdout8MiB、limits縮小のみ。unknown/type/range/旧retry・旧auth種別を拒否します。schema/全体予算違反はexit1・stdout空・固定stderr、library Errは正常JSON結果です。token番号はprobe内部参照で、公開AuthTokenのserialize形式ではありません。

T3のLinux/Windowsは各67試験成功。独立wire/numeric目標を保持し、旧JSON/tag/Promise観測点/公開型inventoryへの全一致は通常試験から撤去しました。[資料の区別](../../contracts/tn5250-wire/README.md)を参照してください。過去の匿名host replayは履歴証拠であり、現在の直接TCP・ログイン・画面適用・完全Session・transport/TLS・PrinterSession・hostserver/UIの完成を示しません。


`display_probe` は受信/ackに加えtyped入力とlogical返信digestを扱う別の厳密schemaです。wire_probeのjobs/op/limits/認証token形式を流用しません。[入力probe手順](native-display-input.md#検証用display_probe)に従い、実画面・入力・返信・digestはRAMだけで比較します。pure表示/入力/READの検証を直接TCP・サインオン・host受理・実UI/IMEの合格へ広げません。
