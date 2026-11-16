# 構造設計: pure hostserver認証・codec

## アーキテクチャ概要

runtime/socket/GUI無しの`ts5250-hostserver`を1crateとして追加する。service module/実client featureは次workが作り、このworkでは空のI/O moduleを作らない。SignonConverterの文字集合は認証固有なのでhostserverが所有し、汎用EBCDIC codecの置換挙動を認証の前提にしない。

```mermaid
flowchart LR
  Probe[verification example / tests] --> H[handshake]
  Probe --> A[auth]
  Probe --> W[wire]
  H --> A
  H --> W
  H --> S[secret]
  A --> S
  W --> S
  A --> C[pinned crypto]
  S --> Z[zeroize]
  H --> E[error / limits]
  W --> E
  A --> E
```

外部clientへ渡すのはpure API/SecretBytesと明示借用だけ。app/transportから呼べるが、逆向き依存を作らない。crate rootはmodule宣言だけを出発点とし、全型を再輸出しない。

## コンポーネント / モジュール

| 予定path | 責務 | 外へ渡すもの |
|---|---|---|
| `src/error.rs` | 固定ErrorKind/Error/code/Display、入力を含まない失敗 | typed Resultのerror。host RCはhandshakeのReplyStatusへ分ける |
| `src/limits.rs` | immutable validated WireLimits/既定/zero capacity | 有限のframe/parameter/diagnostic上限 |
| `src/secret.rs` | Zeroizing storage/固定redacted/明示borrow/clear | non-Clone/Serialize SecretBytes。validated型は可変storageを公開しない |
| `src/wire/{mod,header,parameters,encode}.rs` | header先行検査、exact frame、検査済みparam iterator、全count/length先行encode | Header/FrameView/Parameter/HeaderFieldsとSecretBytes |
| `src/auth/{mod,credentials,conversion,substitute}.rs` | UserId/Password/level/Seed/Factor/Substitute、専用文字変換・計算 | boundedなvalidated型、explicit secret borrow |
| `src/auth/{des,sha}.rs` | protocol手順の独立実装、crypto primitive利用 | 内部のみ。暗号primitiveの一般wrapperを公開しない |
| `src/handshake/{mod,request,reply,diagnostic}.rs` | supported service/close、要求codec、所有reply/metadata/checked ranges/診断 | typed encode/decode/accessors。DSS/HostConnection/非password方式を含めない |
| `tests/data/` | 単一のnumeric Source観測owner/provenance | 通常回帰。vendor source/class・実機payload無し |
| `tests/{wire,auth,handshake,probe}_contracts.rs` | 固定目標/費用/秘匿/異常/compiled子契約 | 通常Rust試験。外部runtime無し |
| `examples/hostserver_probe.rs` | design schema v1の3operation、secret input/固定出力 | JSON検証専用。API互換serverではない |

moduleファイル数はcodingで単なる小分けを増やすためのノルマではない。責務/公開面は固定し、内部helperを同じmoduleへ置ける。表のpathを変更する必要が出たらtasksの対象と判断を同期する。

## インターフェース / データモデル

### 所有と借用

- `SecretBytes`は所有Vecの寿命を管理する。FrameView/Parameterは借用してchecked rangesだけを持つ。元bufferの消去は所有者の責務
- typed replyはSecretBytesを所有し、header/安全なstatus/known field ranges/診断descriptorを保持する。自己参照structを作らず、accessorの都度借用する。未知CPは元frameに残り、借用iteratorで全数触れる
- descriptorはcount上限で確保し、本文は複製しない。singleton duplicateとdiagnostic countを全走査で確認してから成功replyを返す。失敗時も渡されたownerをDropする
- credentialsはnormalized Unicodeとwire表現の両方を保持する。level2/3のcanonical reverseとlevel4のnormalized Unicodeを別経路にし、共通のlossy変換で潰さない
- validated型はnon-Clone/non-Serialize、private storageと固定Debug/Displayを持つ。Seed/Substituteの明示exposeは後続transport用で、Debugの代用には使わない

### 既存crateとの関係

既存baseのAs400Errorは自由文/causeを持ち、汎用EBCDIC codecは置換し得る（上位internal-anchors、root再確認`crates/base/src/errors.rs::As400Error`/`crates/ebcdic/src/codec.rs::Codec::encode`）。本pure契約の固定Error/認証文字規則はhostserver domainのownerとする。既存error/loggerを複製するのではなく、新しいprotocol domainの失敗と表現を定める。base/EBCDICの調査前提をCargoの未使用依存へ変えない。使う資産が無い段階で名目だけのpath依存を追加しない。将来汎用codec/logger等が必要になった利用側はそのownerを直接使う。

### crypto / zeroization

fixed候補はdes0.9.0、sha1 0.11.0、sha2 0.11.1、hmac0.13.0、pbkdf2 0.13.0、zeroize1.9.1（research F9/F12、D3）。必要zeroize機構を明示featureへ置き、Cargo.lockとlicense/MSRV/featureの根拠を記録する。DES/SHAのcore/schedule Dropは確認対象で、PBKDF2/HMAC内部一時値/全OS copyの消去保証ではない。

自前の中間byte/unit/outputは可能な範囲でZeroizing storageにし、長さ/確保/失敗前後の所有を明示する。公開認証型に自由文causeやderived値を持つDebugをderiveしない。secret ownerのclearは通常試験で観測し、Dropはpinned dependencyの実装/型/所有経路を根拠にする。unsafeで解放済みメモリを触らない。

## 処理フロー / シーケンス

1. UserId/Password/Factorは入力の所有/単位上限/正規化後の情報保持を検査してvalidated型になる。誤入力の値はerrorへ出さない
2. 明示Seed/levelとCredentialsを使い、protocolに必要な変換・hash/KDFを行う。resultは秘密ownerに移し、自前中間bufferを消す
3. requestはtemplateとparamsを作り、wireの全length/count計算を通過してから1つのSecretBytesへencodeする
4. responseはHeaderで確保前limitを検査できる。exact frame/params→expected reply/server/correlation→typed fields/diagnosticsの順に検査し、所有replyを返す
5. probeは全input schema/件数/KDF回数を検査後、3つのpure入口を実行し、安全metadata/一致bool/固定errorだけを組み立てる。全outputをboundedにしてから書く
6. 最終I/O失敗の部分JSONはexit3とともに無効と扱う。終了codeと完全JSONを両方確認するreceiver契約はdesign D4の通り

## fixtureの所有・実装と期待の独立

上位の`acs-authentication.json`/`acs-common-messages.json`/`acs-credential-units.json`、本workの`acs-des.json`/`acs-user-preparation.json`/`acs-attribute-replies.json`/`acs-more-messages.json`を`tests/data/`の単一ownerへ移す。各observations/上位research/designの参照とhashを同期する。数値自体や観測時条件を書き換えない。元workのローカル観測履歴はcommitに残る。

productionの文字変換実装と、外部Sourceから観測した期待は役割が別である。通常試験のexpectedをproduction tableから生成せず、Source numeric ownerと全入力/出力の対応を機械で固定する。productionへJSON parser/fixture実行を持ち込まない。生成/実装するのは確認済みの数値関係だけで、Sourceのswitch/コメント表現を写さない。Source失敗/対象外variantとnative採否の対応は独立の期待policyで明示する。

## 設計判断

- 可変のglobal ledgerやI/O runtimeを持たず、1frame/1計算ごとの有限契約から始める。累積受信/操作期限/取消・retryは後続clientが所有する
- `FrameView`とtyped ownerを分け、汎用parserがhost成功を推測せず、typed parserが秘密本文のコピー/露出を増やさない
- 診断/日付/unknownはraw表現とmetadataを保持する。未知のzero-date/CCSIDを推測して意味値へ変換しない
- probeは全typed requestの別wrapperを増やさず、frame/attributes/substituteの3入口に限定。全要求/その他返答は通常native API回帰が担う

## tasksへの申し送り

基本語彙/秘密/frame→credential/暗号→要求codec→返答/診断→compiled probe/結合/referenceの順がproducer→consumer。Source numeric ownerの移動/参照同期は最初のtaskで扱う。大きい不可分なpure契約を段階的commitにするため、このworkをsubtaskへ再分割しない。各taskはnativeな利用結果と通常回帰を持ち、dummy public APIを一括生成しない。

Cargo/fmt/各OS/原典/実機/変異/aidev/state/taskチェック/commitはrootが直列で所有する。実装を委譲する場合もactive taskの内部Rustだけに限定する。review時は資料/コードを凍結する。各local commit/clean確認後に次taskへ進む。全task後のcross点検、正式test/review/deliverを省かない。
