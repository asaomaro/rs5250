# Native hostserver認証コア

`ts5250-hostserver`は、共通フレーム、パスワード代替値の計算、認証handshakeの要求・返答を扱うpure Rustライブラリです。接続管理とTLSは任意の[`client` feature](native-hostserver-client.md)が担当します。資格情報の取得・保存は上位の責務です。

## APIと所有

| モジュール | 責務 |
|---|---|
| `wire` | 20byte BE header、LL/CP parameter、共通frameの検査・生成 |
| `auth` | 検証済みのuser/password/seed/factor/substitute |
| `handshake` | 属性/seed交換、sign-on、一般service開始、既知close、所有返答・診断 |
| `limits` | 検証済みのframe/parameter/diagnostic上限 |
| `secret` | 消去する所有bufferと明示借用 |
| `error` | 本文・原因文字列を含まない固定分類 |

一般serviceはCentral/File/Print/Database/DataQueue/Commandの6種類、closeはCentral/Database/Command/Signonの4種類です。HOSTCNN、DDM、非password方式、各serviceの業務操作は対象外です。

要求encoderは`SecretBytes`を返します。返答decoderはその所有を受け、expected correlationと必要な`Service`を明示します。本文は元bufferから借用し、未知parameterの順序・重複も保持します。型は各モジュールから直接使います。

資格情報を使わない属性要求の例です。

```rust
use ts5250_hostserver::{
    error::Error,
    handshake::encode_signon_attributes,
    limits::WireLimits,
    secret::SecretBytes,
};

fn attributes_request(correlation: u32) -> Result<SecretBytes, Error> {
    encode_signon_attributes(None, correlation, WireLimits::default())
}
```

共通frameは`FrameView::parse_exact`、parameter全域は続く`parameters()`で検査します。typed返答の`ReplyStatus::HostFailure(u32)`は、構文不正などのlocal errorと区別します。seed返答のheader attributesも明示参照でき、pure層が対応能力を推測しません。

属性のpassword level等は欠落を`Option`で保持します。未知raw値は`PasswordLevel::try_from`で検査します。日付はraw component、診断・user/jobはCCSIDとraw bytesを保持し、暦補正・復号・trimを自動では行いません。一般serviceのstartで追加factor対応が未確認/false、またはsign-on server levelが18未満なら、factorを省略せず拒否します。

sign-onの日付CP1106/1107/1108は最低7byteです。先頭のyear/u16とmonth/day/hour/minute/secondをraw componentとして読み、後続byteも同じ返答ownerに保持します。`RawDate::expose()`は尾部を含む全payloadの明示借用です。尾部の意味は未確認で、自動変換や切捨ては行いません。実機の8byte日付とACSのprefix読取に基づき、以前のexact7検査を訂正しました（client work F12/D35）。

## 入力と費用

`WireLimits::new(max_frame_bytes, max_parameters, max_diagnostics)`のframe範囲は20..=u32::MAXです。既定は32MiB・4096parameter・64diagnostic、個数0は拒否容量です。encoderは長さ/個数を確保前に検査し、返答も本文を検査してからdescriptorを確保します。これはframe単位の上限で、接続全体の受信量・時間・再試行を制限したものではありません。

`UserId`は元のUTF16長1..10と大文字化・数字先頭のQ追加後の長さを検査し、超過を切り捨てず拒否します。passwordは最大128 UTF16 unit、factorは非空かつ4096 UTF8 byte以下です。password共通constructorで一括trimせず、levelごとの規則を適用します。

| password level | 代替値 | 計算 |
|---|---|---|
| 0/1 | 8byte | 当該ホスト認証手順のDES |
| 2/3 | 20byte | SHA-1、限定した末尾unitの除去 |
| 4 | 64byte | UTF8 password、PBKDF2-HMAC-SHA512/10022回と最終SHA512、末尾trimなし |

呼出し総数・同時実行数・seedのentropyは利用側が管理します。所有済みの不正な巨大Stringの消去費用はcallerが確保したcapacityに比例するため、外部入力にはbyte上限も必要です。

## 秘密と依存

`SecretBytes`と認証/返答型の通常Debug/Displayは本文を出しません。`expose*`の戻り値は明示的な秘密借用なので、ログ・JSON・エラーへ載せないでください。

自前bufferは`Zeroizing`、所有transfer、明示消去で管理します。暗号依存の消去featureも有効です。ただしcallerに残るcopy、serde/暗号依存の全一時値、stack・レジスタ・OS buffer・以前の確保領域の完全消去は保証しません。解放後memoryを観測したという検証ではありません。

| 通常依存の固定版 | 使用目的とfeature |
|---|---|
| zeroize 1.9.1 | `alloc`、自前Vec/String等の所有と消去 |
| des 0.9.0 | `zeroize`、protocol用DESのkey schedule |
| sha1 0.11.0 | default featuresなし、`zeroize` |
| sha2 0.11.1 | default featuresなし、`zeroize` |
| hmac 0.13.0 | `zeroize`、PBKDF2の依存版と消去featureの明示 |
| pbkdf2 0.13.0 | default featuresなし、`hmac`、固定回数のbytes API |

各固定版manifestのlicenseはMIT OR Apache-2.0（zeroizeの表記順は逆）です。最低Rust版はsha2が1.88、他の上記5依存が1.85で、このrepoは1.100.0を使用します。HMAC/PBKDF2内部の全一時copy消去をfeature名から保証しません。これらのprotocol計算をTLSや秘密保存の方式選定へ流用しません。serde/JSONはverification用dev依存です。

## buildと通常試験

依存cacheを事前に用意して実行します。

```sh
cargo build -p ts5250-hostserver --examples --offline --locked
cargo test -p ts5250-hostserver --all-targets --offline --locked
cargo clippy -p ts5250-hostserver --all-targets --offline --locked -- -D warnings
```

blackbox試験はcompiled exampleを起動するため事前buildが必要です。専用`--target-dir`は全commandで揃えます。WindowsはWindows/MSVC成果物を別途buildします。[Windows手順](windows-native-verification.md)を参照してください。

このpackage/examplesは、両OSでnode/npmがPATHから解決できない環境と空のtarget領域でもbuild成功を確認しています。通常試験はACS/Java/Node/実機を使いません。child harnessは絶対path、Node無しPATH、秘密環境の除外、専用空cwd、並行pipe drain、有限期限、kill/waitを使います。

## 検証用probe

`hostserver_probe`は引数無しでstdinのJSONを1要求受け取ります。Linuxでの最小例です。

```sh
printf '%s' '{"version":1,"operations":[]}' | PATH=/no-node-runtime ./target/debug/examples/hostserver_probe
```

PowerShellでは次のように実行できます。

```powershell
'{"version":1,"operations":[]}' | .\target\debug\examples\hostserver_probe.exe
$LASTEXITCODE
```

応答例は`{"results":[],"version":1}`、終了codeは0です。JSONのキー順は不問です。

| kind | 必須field |
|---|---|
| `frame` | `bytes`: u8配列 |
| `attributes` | `bytes`: u8配列、`correlation`: u32 |
| `substitute` | `user`/`password`: u16配列、`level`: u8、`client_seed`/`server_seed`: 各8個のu8、`expected`: 0..64個のu8 |

topは`version:1`と`operations`だけです。未知・重複・不足・null・float/負数・範囲外を拒否します。stdin1MiB、64操作、level4計算16操作、stdout64KiBに制限し、全schemaと費用を先に検査します。UTF16の不正列やnative入力制約は形の正しい操作のAPI errorとして扱います。

| exit | 意味 |
|---|---|
| 0 | 全APIの解析/計算が成功し、全比較一致（host RCは別metadata） |
| 1 | API拒否または比較不一致 |
| 2 | schema/入力上限/引数不正。schemaは固定invalid_request JSONだけ、引数不正は固定stderrだけ |
| 3 | local read/write/flush失敗 |

受信側は終了codeと完全JSONの両方を検査します。全体を組み立てた後の最終I/Oでも部分JSONが残り得るので、不完全出力を結果として使いません。本文・seed・user/job・診断・derived digestは出力しません。

## 検証範囲と後続client

packageはLinux/Windows各50testとNode無しPATHの7test binaryで確認しました。再実行やfixture行数を別test数へ加算しません。統合結果は[統合検証記録](../../.aidev/works/20261116-native-hostserver-auth-core/integration-verification.md)に記録します。

| 合成目標 | nativeの結果 |
|---|---|
| 要求53入力 | wire45一致、HOSTCNN2/省略factor6を拒否 |
| 属性6入力 | 4decode、duplicate1/missing1を拒否 |
| 診断2parameter region/4message | 各7raw field/CCSID等を照合、Source getterのtrimと区別 |
| 認証765入力 | 数値一致357、user拒否170、password拒否210、全trim拒否28 |
| 追加認証600入力 | 数値一致168、user拒否300、長さ拒否30、DES拒否102 |

Source成功数をnative成功数へ配賦しません。数値ownerは通常test dataで、原典コードや実機payloadを同梱しません。pure計算/codecの成功を実接続・host認証・TLS・GUI・macOSの成功へ読み替えません。

接続先、TLS/証明書検証、entropy、correlation、stream分割受信、期限/取消、host RCと追加factorの能力確認は任意clientが所有します。資格情報の取得・保存、各serviceの業務操作は上位/後続の責務です。このpure構成単独の試験を実接続の合格へ広げず、接続検証はclientの手順と証跡を参照してください。seed失敗variantの実機、日付/期限と未知尾部のhost上の意味は未確認です。
