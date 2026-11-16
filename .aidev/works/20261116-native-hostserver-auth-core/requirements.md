# 要件: nativeホスト認証と共通pure codec

## 背景 / 課題

統合work `20261116-native-hostserver` T2/H0が求める、hostserverの認証計算とsign-on要求/返答を、Node/Java/実socket無しで利用できる状態を作る。統合work T1は0989df0で調査・設計・点検をlocal commit済み。ユーザーは新規ユーザー向け/Tauri/Node排除/互換・移行code不要、taskごと検証・独立点検・local commitして停止せず継続を指示した。

上位research F4–F13と数値ownerは入口であり、詳細admission/DES/異常応答/予算/secret寿命まで確定済みではない。rootがACS同梱binary原典を開き、独立計算と合成観測で事実を固めてから設計する。旧TS API・汎用EBCDIC変換で代用しない。

## 目的 / ゴール

- clientを作る開発者が、有限な資源と明示的な秘密の寿命で、ホスト認証の入力・計算・要求/返答を正確に扱える状態
- malformed/過大/未知の入力や情報損失を検出でき、panic・黙った切捨て/方式降格・秘密の一般露出が起きない状態
- Linux/Windowsで同じpure契約を再現でき、後続の接続workがsocket無しの数値根拠と型を使える状態

charterは無い。上位hostserver AC1/AC2/AC3/AC5/AC7と親移行T11へ紐付く。

## ユーザーストーリー

- US1: native clientの開発者として、ホストの属性と資格情報から認証要求を作り結果を読めるようにしたい。なぜならNode/JavaやGUIへの依存を持たず同じ認証規則を使いたいから。（受け入れ: AC1, AC2, AC3, AC6）
- US2: 運用者として、不正な入力・返答や秘密の寿命を確実に管理したい。なぜなら認証が失敗した際にも誤送信・情報露出や無制限確保を起こしたくないから。（受け入れ: AC2, AC4, AC5）

## スコープ

### 対象

- 共通20byte host header/LL-CPのchecked decode/encodeと有限資源、serviceごとのtemplate/意味から独立した入口
- credential入力の単位/長さ/文字/正規化/情報保持、秘密owner、対応password-level0/1・2/3・4の計算とseed/substituteの扱い
- sign-on属性要求/返答、資格認証要求/返答、一般service seed要求/返答と開始要求/返答、既知serviceの終了要求のpure codec。明示的に対応するservice/variantを列挙する
- unknown level、追加認証要素、返答パラメータの順序/重複/未知、欠落とhost失敗の扱いを原典から定める。未対応を偽の値/成功へしない
- 合成fixture/独立計算/通常回帰、有限budget/秘密非露出の失敗注入、compiled probe、Linux/Windows/Node無し、原典と未確認の記録

### 対象外

- TCP/TLS/DNS/port mapperの実I/O、接続/相関dispatch/再送、ホストへの実認証、サービス業務操作、アプリ認証/認可/設定・秘密の永続化
- DDM DSS/security、TN5250/3270/VT、GUI/OS IME、MCP/HTTP/サーバーへの結線
- Kerberos/token等のpassword以外の認証方式の実装。未対応は明示拒否し、passwordへ黙って置換しない
- 旧Node/TS APIや設定の互換層・初回移行/変換、実envの読取・実資格情報/通信/digest/vendor codeの追跡、中間push、mac実機確認済みという主張

## 機能要件

- ACS原典のbyte/定数/手順という事実から独立に書く。ACSの切捨て/全空白例外/追加要素無視等をnativeへそのまま持ち込まず、観測と採否をdecisionsへ残す
- UTF16 unit・Unicode scalar・EBCDIC byteとAPIの文字列を区別する。admissionで受理できない値/曖昧な正規化は要求の生成前に分類付きで拒否し、他ユーザー名や別passwordへ黙って変えない
- 計算の出力とsecretを含むframeは通常Debug/Display/ログ/serdeへ出さない。必要なI/O利用側へは明示入口で渡し、所有するbufferの消去とコピーの限界を記録する
- 共通frameとparamsは長さ/offset/overflow/個数/予算を検査する。型/数値/未知/重複の扱いはservice codecが判断し、不完全な入力から成功を作らない
- host error code/必要diagnosticsを保持しながら、一般errorへ資格情報/host text/jobを含めない

## 非機能要件 / 制約

純粋なRustライブラリと通常build/test/probeはNode/Java/ACS/実機・ネットワークに依存しない。tn5250と同位で相互依存せず、base/EBCDICのownerを使う。socket/GUI/runtime/loggerをpure利用側へ強制しない。有限費用・秘密の寿命/固定エラーとprimary出典を具体的に設計する。

原典/実機/OS/Cargo/fmt/CLI/commitはroot専管。独立contextは内部点検と許可されたRustだけ。ACS/JTOpenのcreative code/comments/source/classをrepoへ持ち込まない。実機検証は本workの必須成功条件ではなく、後続client workがhost認証/TLS/closeを確認する。ここでpure fixture成功を実機成功へ読み替えない。

full×autonomous、上流独立点検、task単位の必要試験・点検・strict・local commit成功/clean後に次へ。commit後も上位未完了workへ進む。新しい必須判断が無ければ確認待ちを作らない。

## 完了条件 (受け入れ基準)

- [x] AC1: 新規nativeの共通header/LL-CPとsign-on/seed/start/既知closeのpure利用入口が、合成要求/返答から検証でき、Node/TS互換入口が無い
- [x] AC2: credential admission/単位/情報保持とpassword-level0/1・2/3・4の計算が、原典の複数観測と独立計算に対応し、境界/未知level/不足入力を明示扱いできる
- [x] AC3: 返答の属性/host結果/必要diagnosticsを区別でき、parameter順序/欠落/重複/未知/長さと追加要素の契約が明示され、偽の成功/切捨て/方式降格を作らない
- [x] AC4: 外部由来bytes/文字/長さ/個数/分割/過大/異常に、有限費用でpanic/越境/無制限確保なしに対応できることを通常回帰と境界・失敗注入で確認する
- [x] AC5: credentials/substitute/seed/frame/host診断の一般Debug/Display/ログ/serde非露出、所有bufferの消去範囲/限界とコピー境界を、sentinel・失敗経路と依存現物の根拠で検証する
- [x] AC6: Linux/Windowsでbuild/test/compiled probeがNode無しで成功し、原典/fixture/実装/未確認を追跡でき、後続clientと統合workへ具体的なnative契約を渡せる

## 未確定事項 / 確認したいこと

admission/正規化、DES folding/seed carry/UTF16境界、Unicode uppercaseと国別alias、password level4 salt/KDFと未知level、返答CP/duplicate/固定offset/diagnostics、finite budget/secret/crypto依存の構造と消去範囲、probeの秘密非出力仕様はresearch/designで確定する。新たなユーザー判断が必須な事項は現時点で無い。

## 調査不足の自己評価

wire/暗号/Unicode/情報損失/外部返答と秘密の境界があるためresearch必須。上位の数値ownerを使う際も、その原典と実観測条件をrootが開いて確認し、受理範囲の推測やhelper成功から上位host成功への飛躍を避ける。
