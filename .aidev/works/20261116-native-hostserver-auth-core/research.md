# 調査: nativeホスト認証と共通pure codec

数値ownerの現所在地は `20261116-native-hostserver-auth-core/fixture-owners.md`（.aidev/works相対）。観測時の裸ファイル名は同表で解決し、通常試験dataを単一ownerとする。

## 調査の問い

- Q1: credentialのUnicode/UTF16/特殊文字/正規化/admissionで何を維持し、Sourceの情報損失をどこで拒否するか
- Q2: DES/seed carry/SHA/PBKDF2/UTF8・UTF16/saltの正確な手順と独立目標は何か
- Q3: 共通header/LL-CP、sign-on/seed/start/closeの要求/返答・追加factor・param順序/重複/未知/diagnosticsのbyte契約は何か
- Q4: 費用/不正/分割/secretの限界とnativeな型・依存の実現性は何か
- Q5: 既存workspace/probe/通常試験/Windows/Node無しとの結線はどこか

## 判明した事実

- F1: 上位0989df0のresearch F4–F13/F20、primary-sources.jsonとnumeric ownerが出発点。rootが改めて実ACS同梱AS400/SignonConverter/SignonExchangeAttributeRep/SignonInfoRep/AS400XChgRandSeedReplyDS/AS400StrSvrReplyDSをCFRで開き、public setter/resolve/checkPasswordと計算の該当methodも直読した。source/class/creative codeはscratchのみ、版/hashは上位に一元化
- F2: 実ACS AS400ImplRemote.encryptPassword/generateToken/generatePasswordSubstituteをroot直読。合成user長0..10×password長0..10×4seed組=484をfreshJVM2回一致で取得。独立Pythonの別DES provider・別に書いた手順ですべて一致した。providerは既知DES primitive vectorでも確認。server seed+sequenceの64bit繰上がり/巻戻り、user9/10byte折畳み、password8/9/10境界を含む。acs-des.jsonはraw helperの数値事実であり、空user/passwordや任意byteをpublic/hostが受理する証明ではない
- F3: 実ACS public AS400.setUserId→resolveUserId→SignonConverterを1BMP unit全65536×freshJVM2（English locale）で観測。forward受理115/拒否65421、SHA-1用reverse converterまで受理96。digit先頭Q、sharp-s/ligatureのString大文字化は複数unitへ展開。Rust1.100の文字列uppercase＋観測済みforward変換による独立経路はBMP全体の受理/拒否集合と出力が一致した。単位ごとのDES password uppercaseはCharacter.toUpperCase相当で、String uppercaseを流用するとsharp-s等で異なる（上位F8の107受理tableが根拠）。全複数文字列や全補助scalarの集合を全数測定したという主張ではない
- F4: 上位765行は0/1成功80、2/3成功208、4成功120。2/3は独立SHA-1、4は独立salt/UTF8-PBKDF2-HMAC-SHA512/10022/64byteと最終SHA512が一致。rootが実binaryのgetPassword/generateSaltForPasswordLevel4/generatePwdTokenForPasswordLevel4/generateSha512Substituteを再直読。2/3は末尾UTF16 0000/0020/3000をtrim、全空白時Source配列例外。4はtrimせず、saltの最後4unitがsurrogate片割れになるとJDK UTF16BE encoderはFFFDへ置換。PBEKeySpecのコメントのUnicodeという語から入力をUTF16BEと推測しない
- F5: Source public user setterは元のUTF16長<=10を検査後String uppercase、resolveでdigit先頭にQ、requestはwireの最初10byteをコピーする（上位F10/F11）。正規化後11unit以上は別userへ切られる経路がある。password setterはnullと>128unitのみ拒否、DESはQ付加後<=10unit/特殊converter、2/3と4は空/先頭starを拒否する。nativeでの情報保持/空/全trim/未対応unit/未知level方針はdesignで明示する
- F6: 共通header20byteは上位F13。SignonExchangeAttributeRepはRC@20、getServerVersion@30/Level@40を固定読取りし、param検索を42から行う。合成6frame×2JVMで、最初2paramの順序変更だけでSource version/levelが別数値になり、duplicate password-levelは先勝ち、欠落は0、空成功bodyは配列例外になることを測定した。acs-attribute-replies.jsonは実機がその順序/重複を送る証明ではない。nativeのchecked TLV/duplicate/欠落契約を固定offsetの偶然へ依存させないための材料
- F7: SignonInfoRep/AS400StrSvrReplyDSはRC@20、params@24。infoは日付CP1106/1107/1108、serverCCSID1114、user1104、warning112C、startはjob111F等を読む。AS400ImplRemote.parseMessages/parseMessage（実binaryの同名methodをroot直読）はcount112A/u16、message112Bが可変長のCCSID/置換CCSID/severity/type/id/file/library/text/substitution/helpを含む。sourceは外部LL等を十分検証せず、nativeの予算/長さ安全性にはならない。本文/identifier/診断を一般Debugへ流さずbyte/CCSIDを保持する必要がある
- F8: .env.verifyを読み、rootが5一般serviceの匿名7001 seed交換を実ACS request/reply class経路と独立bounded socket経路で2反復（各別接続）した。全serviceで要求28byte、返答32byte、template12、F001、RC0、seed8byte。Source accessorのseedが同じ受信wire@24..32と一致することもRAM内で確認。認証/7002/データ操作は未送信、raw/seed/job/digestは保存せずlive-seed-observations.jsonのsafe metadataのみ。Rust/TLS/host認証の成功ではない
- F9: rootが依存のprimary API/manifest/sourceを確認中。sha1 0.11.0とdes0.9.0をscratch cwdのcargo infoで取得し、各MIT OR Apache-2.0/MSRV1.85、zeroize featureを確認。sha2 0.11.1はMSRV1.88/同license/zeroize。実DropでDES schedule/SHA core stateを消去する。PBKDF2 0.13.0のpbkdf2_hmacはbytes入力で、内部の一時出力の完全消去まで保証していない。zeroize1.9.1は所有Vec/String等の消去機構で、caller/依存内部/OS/processorの全copy消去は主張しない

- F10: 実ACS SignonInfoReq/AS400StrSvrDS/SignonExchangeAttributeReq/AS400XChgRandSeedDSを改めてCFRで直読。7003はclient version1/level10（hostcnn7103は0）、7001はheader attributes0300/template8、7002は0200/template2/auth type1/3/7。7004はtemplate1/clientCCSID1200/password1105/user1104、serverLevel>=5で1128、>=18かつ非空でUTF8/1208 factor112F。7002のfactor overloadは非空factorを同じ112F/1208へ入れるがlevel引数自体は無い。metadataをcallerが確認する契約と、無視されたfactorをnativeが成功扱いしない方針が必要
- F11: 中央serviceのseed/start、7002 factor、既知close4種を合成11frame×freshJVM2で一致。acs-more-messages.jsonの時刻seedは20..28を明示zero-normalize。AS400EndJobDSはE000→1400/20byte、E004→1FFF/40byte/template20、E008→1004/20byte、E009→7006/20byte。その他idを与えるとreq0になる分岐なので、nativeで全serviceへ同じcloseを作る根拠にしない
- F12: dependency APIは実際に開いたdocs.rsの固定版とローカルprimary source/Cargo.tomlで確認（des0.9.0、sha1 0.11.0、sha2 0.11.1、pbkdf2 0.13.0、hmac0.13.0、zeroize1.9.1）。DES/SHAのzeroize Dropとdigest/block-bufferの機構は存在する。一方HMACのkey-derived blockやPBKDF2のU中間値の全一時copy消去は保証されない。これは依存内部/コンパイラ/OSまで完全消去を主張しない制限として残す。通常secret owner/error/Debug非露出と自前bufferの消去は別に実装・検証する

## 影響範囲

新規hostserver pure crate/workspace/lock、tests/dataのnumeric owner、compiled probeと両OS手順。上位の観測numeric ownerは製品通常試験が.aidevへ依存しないようcodingで単一の試験data ownerへ移す案をdesignで決める。I/O featureは後続clientが所有する。

## 実現性 / リスク

admissionとraw helperの違い、Source切捨て/配列例外、parser固定offset/unknown/diagnostics、KDF費用と秘密の消去限界が主なリスク。原典手順と数値から独立に書き、Source表現を写さない。全項目の設計・通常native試験はまだ未実施。

## 実装アンカー

- A1: 上位primary-sources.json、service-anchorsの認証/共通、F1–F9に記した原典class/methodと数値owner
- A2: Cargo.toml workspace members/default-members、rust-toolchain.toml、crates/tn5250/Cargo.tomlのdev-only probe依存
- A3: crates/tn5250/examples/display_probe.rs Strict/schema先行/Count、tests/wire_probe_contracts.rs childのenv隔離/絶対path/pipe drain/timeout/Drop kill+wait。コードをそのまま複製する指示ではなく既存検証規範の索引
- A4: docs/reference/windows-native-verification.mdの同target-dirのworkspace/examples build/test/clippy、各probe referenceの明示examples事前build。workspace buildだけではcompiled probeを生成しない
- A5: 新規crates/hostserverの具体module/API/default budgetは未確定（designで固定）

## 実装時の注意

通常試験はJava/ACS/Node/実機無し、hostserver↔TN依存無し。secret文字列/derived bytes/診断はassert失敗/child stderrにもそのまま出さない。Source fixtureとnativeの受理方針を同じ成功件数にしない。旧user/API/設定の移行入口は不要。

## designへの申し送り

- Q1/Q2: F2–F5と上位numeric ownerがnative admission/計算の実装起点。normalized userが10unitを超える場合を切捨てず拒否する。passwordのString uppercaseとDES単位uppercaseを分ける。空DES/空SHA/全trim/国別alias/未知levelはSource事実とnative採否をdesignで固定する
- Q3: F6/F7/F8/F10/F11を起点にgeneric header/paramsと型付き認証codecを分離する。順序/欠落/重複/unknownや診断のraw bytes/CCSIDを保持し、fixed offset/0 defaultからの暗黙降格を避ける。hostcnn等の対象外variantは公開契約で明記する
- Q4: 有界な入力・count-before-allocate・checked offsetと消去可能owner/固定errorを具体化する。cryptoはF9/F12のfixed dependencies/featureを候補とし、制限を記した上で使用する。DES/SHA1はhostプロトコル用だけで、TLS/アプリsecret保存へ流用しない
- Q5: A2–A4によりworkspace/独立crate/probe/test fixture/Windows明示examples buildを結線できる。default-membersのserver buildだけで新pure crateの試験を代替しない。full test/check/Node無しは実装後にrootが直列で行う
- 実機は属性/匿名seedの照合まで。本workから認証/サービス業務操作へ広げず、後続clientへその未確認を渡す。新規利用者の判断が必須な事項は現時点で無い
