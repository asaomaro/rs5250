# 仕様: nativeホスト認証と共通pure codec

## 概要

`ts5250-hostserver`のpure入口を新設する。checked frame/LL-CP、明示credentials・秘密owner、password level0–4のsubstitute、sign-on/一般service handshakeのcodecを提供する。socket/Node/GUI/runtime/設定探索は使わない。Sourceの正常な数値/要求へ合わせ、切捨て/固定offset誤読/暗黙方式補完/配列例外はD2のnative契約へ置き換える。

## 設計方針

crateのmoduleを`error`/`limits`/`secret`/`wire`/`auth`/`handshake`に分け、型は各ownerから使う。rootで全再輸出しない。authの文字規則は専用で、汎用CCSID37 codecを認証の代用品にしない。pure計算に対して呼出し側が明示的にseedを渡す。entropy取得と実I/Oは次workへ残す。

## 対象範囲

新規`crates/hostserver`、workspace/lock、同crateのtests/data/通常回帰・`examples/hostserver_probe.rs`、専用referenceと既存Windows手順。上位のnumeric観測ownerを通常試験dataへ単一移動し、上位資料の参照を同期する（旧API/データ移行機能ではなく開発fixtureの配置変更）。Source code/classは含めない。

## 依拠する既存の事実

- 現物/出典はresearch F1–F12/A1–A5。Sourceの版/hashは上位`20261116-native-hostserver/primary-sources.json`、数字と条件は各numeric owner/source-observations.json
- F2の484 DES・独立計算、F3の全BMP user preparation、F4の上位765/独立SHA/PBKDF2、F6の6異常属性、F8の5service匿名seed2経路2反復を根拠にする。これらはnative成功件数ではない
- F7/F10/F11のrequest/response/diagnostic/closeのclass/methodをrootが実binaryで直読。F9/F12は依存primary API/manifest/消去限界の根拠
- 既存のprobe/build/test結線はA2–A4と上位internal-anchors。hostserverの依拠できる既存製品実装は無い（workspace6crateとcrate入口を確認済み）

## インターフェース / データ構造

### error / limits / secret

- `error::Error`は固定`ErrorKind`のみを持つnative Error。Debug/Display/Error/sourceへ入力本文や原因文字列を入れない。分類はheader/length/truncation/trailing/limit/duplicate/missing/reply mismatch/unsupported level/service/factor、credential/substitute/diagnostic不正、確保失敗を区別する。hostの非zero RCはdecode不正と別の`ReplyStatus::HostFailure(u32)`として返す
- `limits::WireLimits::new(max_frame_bytes: usize, max_parameters: u16, max_diagnostics: u16)`はframe20..=u32::MAXを検査。count0は拒否容量で、無制限の意味を持たない。既定はframe32MiB/parameter4096/diagnostic64。設定値をprivateにしunchecked状態を作れなくする。checked合計と確保前検査を使い、確保は`try_reserve`で失敗分類する
- `secret::SecretBytes`は`Zeroizing<Vec<u8>>`を所有し、non-Clone/non-Serialize。`new(Vec<u8>)`で所有を移し、明示`expose()`で借用する。raw ownerには早期`clear()`を用意できるがvalidated wrapperの可変storageは外へ出さない。Debug/Displayは固定のredacted表記のみ。Password/Seed/Substitute/Factor/UserId/機密replyも同じ方針
- caller保持分、serde/暗号依存の内部一時値、コンパイラ/OS/レジスタの全copy消去は保証しない。自前の保有bufferと依存で確認したDrop機構を明記し、unsafeで解放済み領域を読む試験をしない

### wire

`Header`はtotal length/u32、attributes/u16、server/u16、instance/u32、correlation/u32、template length/u16、request-reply/u16を保持する。`Header::decode_prefix`は先頭20byteから宣言長/template/limitを検査し、受信前の確保判断に使える。`FrameView::parse_exact(&[u8], WireLimits)`は全長一致を要求する。

`FrameView`は入力を借用し、templateとparams領域を区別する。`parameters()`はtemplate直後からLL/u32+CP/u16（LL>=6、LLは自身を含む）の全走査を検証し、個数上限/checked加算/末尾一致を確認してからiteratorを返す。dataは`expose_data`等の明示借用からのみ得る。FrameView/ParameterのDebugで本文を出さない。generic wireはserviceの意味・完了・未知CPの採否を推測しない。

`encode_frame(header_fields, template, params, limits)`はlength/template/count/全LLを確保前に計算して検査し、SecretBytesを返す。lengthとtemplate lengthは実入力から作り、callerの不整合値で上書きさせない。失敗時は部分出力を返さない。借用入力の消去はcallerの責務である。

### auth

- `UserId::new(&str)`は元UTF16長1..10を早期検査、locale非依存String uppercase、先頭ASCII digitならQを追加、その後のUTF16長<=10と特殊forward変換を検査する。unknown文字を置換しない。normalized Unicodeとpad済みwire10byteを別に保持する。Sourceのuser全BMP観測とRust比較を回帰へ持つ。正規化後超過はInvalidUserIdで、切捨てない
- `Password::new(String)`は先に所有をZeroizingへ移し、UTF16長<=128を早期検査する。空は明示入力として保持可能で、levelごとの規則で判定する。trimやuppercaseをコンストラクタで共通適用しない
- `Credentials::new(UserId, Password)`は所有を束ねる。`PasswordLevel::try_from(u8)`は0/1/2/3/4だけを受理する。未知値を4や0へ落とさない
- `Seed::new([u8;8])`は呼出し側からの明示値を所有する。Default/entropy/clock取得は持たない
- `password_substitute(&Credentials, PasswordLevel, &client_seed, &server_seed)`はSecretな`Substitute`を返す。Substituteはlevelと8/20/64byteの整合を持つ。`Substitute::from_bytes(level, Vec<u8>)`も検査付きの明示所有transferとして用意でき、誤長は消去して拒否する。汎用の署名/暗号APIへ再輸出しない
- `AdditionalFactor::new(String)`は非空UTF8かつ4096byte以下を検査する。Noneと空のSomeを同一扱いしない

### handshake

一般serviceはCentral E000/File E002/Print E003/Database E004/DataQueue E007/Command E008。sign-onはE009。HostConnection E00B、Kerberos/profile/identity token、DDMはtyped handshakeの対象外で、generic wireの任意u16として保持できることを対応済みserviceへ数えない。

要求入口は`encode_signon_attributes`、`encode_seed_exchange`、`encode_signon`、`encode_start_service`、`encode_close`とする。correlationを明示入力にし、instanceは0を出発値とする。attribute要求はSignonだけ。seed/startは上の6一般service。closeはCentral/Database/Command/Signonだけをenumで列挙する。IFS/print/DTAQの別終了やsocket closeをreq0で代用しない。

返答入口は`decode_attributes`/`decode_seed_exchange`/`decode_signon`/`decode_start_service`。SecretBytesの所有を受け、expected correlationと必要service、WireLimitsを明示入力とする。Headerのserver/reply/correlationを検査し、typed replyは元のSecretBytesとmetadata/検査済み範囲を保持する。自己参照を使わずoffset/rangeを保持し、未知CP/診断/識別子を明示accessorから借用できる。通常Debugはstatus/安全なcountだけで本文を出さない。

## 振る舞いの詳細

### Credentialと計算

各文字規則は観測numeric tableから独立に実装し、逐語的なswitchやコメントは転用しない。UserIdではString uppercase、DES passwordではunit単位の観測済みuppercase変換を使う。国別aliasのwire文字とlevel4のnormalized Unicodeを同一化しない。

- level0/1: digit先頭へQを付けた後10UTF16 unit以下を検査し、特殊uppercase converterでEBCDIC/pad40を得る。explicit space/NUL等の未対応unitは拒否。空DESはSource raw/public準備と同じpad入力の計算を提供するが、hostが受理するとは主張しない
- DES token: userの末尾9/10byteがあれば各byteの2bit片を先頭8byteへ折畳む。passwordの先頭8byteと必要なら残りをpadし、各byte XOR55後に64bit全体を左へ1bitずらしたkeyでfolded userをDES計算し、2片なら出力をXORする
- DES substitute: sequenceはbig-endian64bitの1。server seedへsequenceをmod2^64で加えた値から始め、client seed、user先頭8byte、user残り2byte+pad、sequenceの順に、原典で確認したXOR/DES連鎖を行う。手順の完全な数値起点はF2の独立484目標
- level2/3: 空/先頭starを拒否。末尾0000/0020/3000を除き、空になればInvalidPassword。user wire10byteの専用reverseからUnicode20byteを得る（逆変換不能はInvalidUserId）。tokenはSHA1(user UTF16BE + trimmed password UTF16BE)、substituteはSHA1(token + server seed + client seed + user UTF16BE + sequence1)
- level4: 空/先頭starを拒否、末尾trim無し。normalized userを10unitへspace padし、password最後4unitと不足分spaceを後ろへ置いた14unitをUTF16BEでsalt材料にする。切り出しで生じた不正surrogateはJDKと同じFFFDに置換する。SHA256 salt、UTF8 password bytes、PBKDF2-HMAC-SHA512/10022round/64byteのtokenを作り、SHA512(token + server seed + client seed + user UTF16BE + sequence1)を返す

元のRust文字列はvalid Unicodeであり、孤立surrogateを受理するpublic password APIは持たない。wire/fixtureのu16配列を文字列化する検証入口では不正列を固定errorにし、level4 salt内部の切出しによる置換と混同しない。KDF round/長さはcaller可変にしない。既定CryptoはD3のfixed版/zeroize機構を使用し、最新の依存仕様を推測しない。

### 要求codec

- 7003 attributes: template0、version CP1101/u32=1、client level CP1102/u16=10、optional seed CP1103/8byte。SourceのHOSTCNN7103は対象外
- 7001 seed: attributes0300、template8がclient seed。任意長seedを通さない
- 7004 sign-on: template1/type1/3/7、clientCCSID CP1113/u32=1200、substitute CP1105、user CP1104/wire10byte。server level>=5でreturn-errors CP1128/1byte=1。factorありでlevel<18ならUnsupportedFactorを返し、無視しない。>=18ならCP112FへCCSID1208/u32+factorUTF8
- 7002 start: attributes0200、template2がtype1/3/7とreply1、CP1105+CP1104。factorありならcallerが明示したnegotiated additional-factor supportがtrueであることを要求し、CP112F/1208を追加する。false/未確認ならUnsupportedFactor。pure codecがhost supportを検出したとは主張しない
- closeはSource F11の4種だけ。correlation以外の固定欄は数値目標と比較する。新しい一般service/idを無検討で列挙に足さない

### 返答codec

属性/sign-on/startはtemplate4/RC@20、TLV@24。seed成功はtemplate12/RC4byte+seed8byte、TLV@32。seedのhost-failureはtemplate4または12を受理し、seedの有無を区別する（このfailure variantのliveは未確認）。その他のtemplateは拒否する。expected replyはF003/F004/F001/F002で、serverとcorrelationも照合する。

known singleton CPの重複は拒否、unknown CPは元frameに保持しiteratorから全数参照できる。属性はCP1101/version4byte、1102/server level2byte、1103/seed8byte、1119/raw password level1byte、112E/MFA0/1を読む。成功属性はversion/levelを必須とし、seed/password level/MFAの欠落はOptionで保ち、auth計算時に必要なら明示不足errorへする。未知password levelはraw値を保持し、PasswordLevelへの変換で拒否する。host失敗時に成功用必須属性を要求しない。

sign-onはCCSID1114/u32、user1104（CCSID4byte+最大10byte）、日付1106/1107/1108（~~exact7byte~~、20261116-native-hostserver-client F12/D35の原典/実機観測により最低7byte prefix＋未知尾部保持へ訂正）、warning112C/i32、job111F（CCSID4byte+raw bytes）等を保持する。startはuser/job等を保持する。日付はyear/u16+month/day/hour/minute/secondのraw componentで、GregorianCalendarの繰越や未知のzero-date意味を推測して正規化しない。calendar/expirationの意味と実機確認はclient workへ渡す。

診断はcount112A/u16と繰返し112Bを対応させ、count欠落/不一致/超過を拒否する。message内のtextCCSID/u32、substitutionCCSID/u32、severity/u16、その後7個のu32 length付きfield（type/id/file/library/text/substitution/help）をcheckedに走査し、message LLと末尾一致を検査する。typeは2byteの生表現を保持し、数値にする場合も有効桁を検査する。文字列に勝手に復号せずraw bytesとCCSID/metadataを保持する。unknown CPの本文、診断、user/jobの一般Debug/Display/serde露出はない。

## 費用・異常・秘密の境界

WireLimitsは1frame当たりで、I/Oの累積受信や待ちを制限したものではない。encodeは全部のcount/lengthを先に検査し、decodeは借用走査→必要な小さいdescriptorだけ確保する。診断descriptorはmax_diagnostics、保持本文は元frame1個で二重コピーしない。KDFは128unit/固定round/固定出力で1callが有限、複数callの累積数は後続client/probeが所有する。

認証の一般errorにuser/password/derived bytes/factor/host本文やidentifierを入れない。全失敗経路で所有secret wrapperをDropする。raw SecretBytesのclearと固定Debug/Display、sentinelの秘匿を通常試験へ持つ。Drop消去はpinned依存の現物/型と所有経路で確認し、解放後メモリを観測したという偽の検証をしない。

## 検証probe / 通常試験

compiled `hostserver_probe`はverification専用exampleで、標準入力のJSONを全schema検査してからpure APIを呼ぶ。入力1MiB、1要求64操作、level4計算は16操作まで、出力64KiB、引数無し・未知arg拒否。全深度のduplicate/unknown/type/invalid unit/長さを拒否し、JSON整数とfloatを区別する。通常build/runtimeにJSON依存を強制せずserde/serde_jsonはdev依存とする。

操作は共通frame検査/属性返答検査/credential substitute比較の3種。全要求codec/その他返答の数値比較はnative APIの通常試験が担当する。計算は入力の明示expected bytesと比較し、出力は件数・固定error/status・一致boolと下記metadataだけ。user/password/seed/token/factor/raw frame/diagnostic本文やdigestを出力しない。probeはstdinの機密ownerを消去し、decoded secretsもwrapperに置く。serde内部のscratch copyの完全消去は保証しない。処理/schema/出力上限の失敗では途中結果をstdoutへ出さず、入力を含むstderrも出さない。schema不正とAPIの拒否結果を区別する。process全体の期限/pipe drain/kill+wait/env隔離/無書込はblackbox harnessが担う。

Source numeric ownerはtests/dataへ単一移動し、各観測metadata/上位docsを更新する。通常試験から.aidev/ACS/Nodeを読まない。Source例外とnative errorの採否、HOSTCNNの対象外、factor無視とnative拒否を別の期待として扱い、Source件数をnative合格へ自動配賦しない。固定目標に対する誤出力と境界・秘匿の変異を確認する。

### probe schema v1

トップレベルは`{"version":1,"operations":[...]}`だけ。operationsは0..64。各objectの全fieldを必須にし、null/省略/unknown/duplicateを拒否する。入力optionは作らない。三つのoperationをkindで閉じる。

- `{"kind":"frame","bytes":[u8,...]}`: FrameView/paramsを検査。成功出力はkind/ok/frame_bytes/parameter_countだけ
- `{"kind":"attributes","bytes":[u8,...],"correlation":u32}`: decode_attributesを呼ぶ。成功出力はkind/ok/return_code、version/server_level/password_level/mfa（欠落時は出力null）、seed_present/parameter_count/diagnostic_countだけ。raw本文/user/job/seed/date/instance/digestは出さない
- `{"kind":"substitute","user":[u16,...],"password":[u16,...],"level":u8,"client_seed":[8個のu8],"server_seed":[8個のu8],"expected":[0..64個のu8]}`: user/passwordは検証専用のUTF16 unit入力で、valid Unicodeへchecked変換してnative UserId/Passwordへ渡す。孤立surrogateは固定invalid_utf16、native入力制約は各API error。expectedとの比較boolだけを出す。これは旧JS型の公開互換APIではない

全schema/size/件数/level4計算数を先に検査してから処理する。shapeが正しいAPI負例は各operationの固定errorとして出せる。UTF16用配列/byte配列/decoded passwordもsecret wrapperの所有下へ置く。ユーザー文字列を標準出力の項目名/値/エラーに使わない。

出力は`{"version":1,"results":[...]}`。各成功は`ok:true`、API拒否は`{"kind":"既知kind","ok":false,"error":"固定snake_case分類"}`。substituteは`matched`を返す。exit0は全操作成功かつ全比較一致、exit1はAPI拒否/不一致、exit2はschema/入力上限/引数不正、exit3はlocal I/O失敗とする。schema失敗は固定`{"version":1,"error":"invalid_request"}`だけを返し、引数不正はstdinを読まず固定stderr/exit2。I/O失敗も入力を出さない。出力は全体を上限内で組み立ててから1つのJSONとして書き、operation途中のstdoutを出さない。最終書込のI/O失敗では部分JSONが残り得るためexit3とし、受信側は終了codeと完全なJSONの両方を確認し、不完全出力を結果へ使わない。

## エラー処理 / 異常系

invalid UTF16/normalized長超過、未対応文字/level/追加factor、短いheader/template、宣言長不整合/overflow/LL<6/末尾不足、重複singleton/診断count、reply/server/correlation違いは固定分類へする。未知のhost RCはHostFailure(raw code)として保持し、成功へしない。unknown CPは解析不能な成功fieldへ変換せず明示rawとして保持する。OOM回復の全面保証やhost認証/TLSの成功をpure APIから主張しない。

## ドメイン固有の考慮

ACS原典の事実と複数観測が上位。Source切捨て/誤読/例外はD2の根拠で置き換える。国別alias/UTF16/8byte seeds/level4 encodingとprotocol用DES/SHA1はそれぞれの用途でのみ使う。アプリ認証/認可・保存のAES/TLSへ流用しない。前workのWindowsGUIは未完了のままで、本workのpure試験と独立している。

## 受け入れ基準との対応

- AC1: 入力はF1/F7/F10/F11と各Source numeric要求、typed/native入口とFrameView/encode/probeから合成要求/返答を検証する。対応6一般service/4close/Signonだけを列挙し、互換入口を作らない
- AC2: 入力はF2–F5の484/765/全BMP/独立計算と境界fixture。UserId/Password/level/seed/Substituteのnative経路を直接検証し、切捨て/全trim/未知levelを明示errorにする
- AC3: 入力はF6/F7/F8/F10/F11と合成reply/診断。checked TLV、singleton/optional/raw metadata/host status/factor supportを検証し、Sourceの誤読や暗黙補完を再現しない
- AC4: 入力はWireLimits、全cut/length/count/overflow/不正schema/異常unit/diagnosticの境界・失敗注入。native APIとcompiled probeでpanic/部分出力/無制限確保を防ぐことを確認する
- AC5: 入力はsecret sentinel、正常/失敗/Debug/Display/probeの通常回帰とF9/F12のpinned消去根拠。自前bufferの消去・非露出と依存内部の限界を分けて検証する
- AC6: 入力はLinux/Windowsのbuild/test/compiled probeとNode無しPATH、numeric/source/receipt/公開reference。後続clientへnative型/費用/未確認を引き渡し、socket/host認証/TLS/GUI/mac成功へ昇格しない

## 複雑度の自己評価

新crate・複数module・secret/codec/crypto/probe/fixture配置の横断があるためarchitectureを実施する。独立full work内の不可分pure契約として通常taskへ分解し、詳細researchを省くsubtaskは作らない。
