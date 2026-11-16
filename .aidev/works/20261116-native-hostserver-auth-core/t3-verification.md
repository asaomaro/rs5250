# T3 検証

Signon属性/明示seed/sign-on/一般service start/既知closeのtyped encoderを追加した。Serviceは6一般service、CloseServiceは既知4種類に閉じる。ユーザー名/substitute/factorは検証済み型を借用し、instance0/correlation明示、出力はSecretBytesとする。追加factorのsupport未確認/false、sign-on level<18は省略せずUnsupportedFactorになる。factor中間は固定4100byte Zeroizing、全length/count/LLの費用検査と確保は既存wireへ一元化する（D11）。

LinuxとWindows MSVCで各28test（新規integration8、既存20）が成功、失敗0/ignored0。fmt/clippy警告拒否とWindows buildも成功。各OSのcompiled test binary4本をNode無しPATHで再実行して同じ28caseが成功した。これは追加caseとして数えない。

Source合成53frameを1つのtest内で照合し、wire完全一致45、HOSTCNN対象外2、Sourceが省略するfactorをnativeで拒否6となった。fixtureの時刻seedは明示的にzero-normalizeされた条件で比較し、製品encoderがcallerのnonzero seedを変更しないことは独立の完全byte期待でも確認した。

その他の通常回帰はu16全値でのService/CloseService閉包、level0–4×6service、sign-on server level4/5/17/18、一般service supportのNone/false/true、UTF8最大4096byteと内部NUL、各要求経路の全長exact/one-less・parameter exact/one-less/zero、秘密の固定Debug/Displayを確認した。誤長substituteは前段のvalidated ownerで拒否する。

rootが10種の意味破損を直列に注入し、auth type/seed attributes/factor閾値/未確認support/return-errors閾値/CCSID/database close template/instance/limit迂回/service追加のすべてでruntime failureを確認した。compile rejection0、source bytes復元済み。原典5classの直読とSource53の独立scratch header/TLV走査はrootが担当し、別contextのauthor/reviewerは内部Rust/数値/仕様だけを扱う。

詳細の安全な件数と対象source hashはt3-verification.json。source/実wire/資格情報/実seed/derived digestは保存していない。この検証はpure要求codecであり、送信・実認証・TLS・GUI/mac成功ではない。typed返答/probeと正式test/review/deliverは後続task/工程で実施する。
