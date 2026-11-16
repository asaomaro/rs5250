# Hostserver split candidate（未承認の設計案）

2026-11-16。root許可のread-only shellで、このworkのrequirements/research/internal-anchors、親`20261114-rust-webview-migration/tasks.md`とrequirementsのAC定義を読んだ。以下の「確認済み」は内部資料／前回のRust現物棚卸しの事実。「提案」は原典research後にdesign/architectureで判断する候補であり、子work作成・承認・tasks/state更新はしていない。外部／移行元／ACS／env／実機にはアクセスせず、build/test/fmtは実行していない。編集は本ファイルのみ。

## 確認済みの出発点

- 親T11はT9（base/EBCDIC/SCS）だけを先行依存に持ち、対象サービスは追加分解待ち。親T10のSession/transport/TLS/trace/PrinterSessionは未完了で、T10-4も親台帳上未チェック。hostserverをその完了待ちにする依存は現在ない（親tasksのT10/T11）。
- 親T7は新規設定・秘密永続化、T13はHTTP/WS/MCP等のnative結線・認可。hostserver requirementsは両者を対象外の別ownerとしている。親T13はT11完了を依存に持つため、hostserverの基本利用をT13へ逆依存させると循環する。
- 親AC7は公開API/クライアント依存/認可/入力境界、親AC8は認証オフ/admin/一般・設定所有・信頼/秘密の受理露出、親AC11は原典/実測・矛盾/未確認の追跡。このworkのAC7はOS/build/compiled/引継ぎであり、同番号を同義にしない。
- hostserver crate/transport/sign-on暗号/SQL値型/service clientはまだない。base/ebcdic/scsには公開入口があり、TN reader/budget/BytesはTN所有なので直接依存先にはしない（internal-anchors §§1–6、Rust入口はbase/lib.rs、ebcdic/lib.rs、scs/lib.rs）。
- rootのresearch F4–F11は属性交換・credential変換/hash・共通要求constructorの初期事実。F7の実機確認は匿名属性照会/closeのみで、認証・TLS・native Rust client成功ではない。F9の合成hash、F11の要求42行もサービス操作成功の証明ではない。
- Q3–Q10はresearch進行中。サービス毎の相関/継続/副作用/取消、handle cleanup、strictness、native値/async/TLS/暗号依存、実機専用資産の範囲は未確定。以下の依存はソフトウェア責務案であり、未読protocolの依存を確定するものではない。

## 提案: 独立して検証・着地できる10子work

仮IDを用い、現親tasksへ自動で追加しない。原則1つのhostserver crate内の責務moduleから始める候補とし、子work数をcrate数へ直結させない。H0/H1はempty stub基盤ではなく、下記の実consumer/公開利用結果を持って完了する。

| 仮ID / 子work候補 | 提供する完了単位 | 先行依存候補 | このwork ACの主要分担 |
|---|---|---|---|
| H0 native-hostserver-auth-core | bounded host frame/parameter読み書き、固定分類エラー、credential admission/単位・秘密owner、対応password-levelの実計算。**signon要求/返答のpure codec**まで接続し、fixtureと独立計算で利用可能にする | 既存base/ebcdic。root Q3/Q4確定 | AC1/2/5、AC3のsignon値、AC7のpure/両OS部分 |
| H1 native-hostserver-connection | TCP/TLS、port選択、signon属性/資格認証、service開始/closeの実client。明示平文・検証付きTLS・deadline・相関・中断をbounded transportへ接続。少なくとも属性照会と認証結果を返す実利用入口 | H0。TLS/暗号/async選択のdesign。接続先/専用検証条件 | AC2/4/5/6/7、AC3の接続結果 |
| H2 native-hostserver-program | command実行、program/service-program typed引数・戻り・メッセージ、PCML読取/変換と実callへの接続。handle/異常/cleanup/部分副作用を含む | H0/H1。Q6の実call owner確定 | AC1/3/4/5/6/7 |
| H3 native-hostserver-database | SQL connection/statement/parameter marker/result/diagnostics、精度保存decimal/date/time、Null、Unicode/DBCS/GRAPHIC、LOB読書き、transaction/close/cancelの基本owner | H0/H1。Q5確定 | AC1/3/4/5/6/7 |
| H4 native-hostserver-sql-workflow | 取り込み・batch・plan関連の実操作。CSV/SQL分割を既存baseから利用し、行別結果/部分commit/rollback/retry境界を明示 | H3。plan生成がprogram callを要する場合のみH2へ追加依存（未確定） | AC1/3/4/5/6/7 |
| H5 native-hostserver-lists | QGY系一覧の取得/継続/handle close/型付き項目。対象一覧種類を原典棚卸しで列挙し、上限到達・中断時cleanupまで独立検証 | H0/H1。原典がprogram-call方式ならH2（未確定） | AC1/3/4/5/6/7 |
| H6 native-hostserver-spool | spool一覧/属性/本文取得、netprint側の要求・返答、取得SCS→既存ScsDecoder/HTMLまでの実consumer。取得結果のCCSID/job境界とSCS失敗を保持 | H0/H1、既存SCS。QGY一覧が同一ownerを使うならH5、program callが必要ならH2（原典で確定） | AC1/3/4/5/6/7 |
| H7 native-hostserver-ifs | IFSの一覧/stat/read/write/create/remove等、path/CCSID/offset/部分I/O/close。専用資産の副作用試験と中断時の状態を含む | H0/H1。共通service開始の適用範囲はQ7で確定 | AC1/3/4/5/6/7 |
| H8 native-hostserver-data-queue | DTAQの属性/送受信/待ち等を原典機能索引へ対応付け。破壊的receiveの完了不明・取消・自動retry禁止境界を実結果へ接続 | H0/H1。Q7確定 | AC1/3/4/5/6/7 |
| H9 native-hostserver-ddm | DDM record領域の接続/形式/位置決め/read/write/lock/closeと結果型。共通host frameと異なる経路なら独自codec/開始方式を明記 | H0の秘密/型/予算の必要部分とH1のI/O部分。**同一host-server bootstrapとは未確定** | AC1/3/4/5/6/7 |

全子workにAC5と両OS/Node無しのAC7を持たせる。AC6は安全な複数実機観測と未確認条件を各service単位で記録するもので、H1の認証成功を全service成功へ配賦しない。専用資産が得られない変更操作は機能を消さず、実装・通常試験とlive未確認を分離して親へ返す。

H3のLOB/transactionを取り込み子workへ先送りすると、基本statement/resultの寿命が決められないためH3側のownerとする。H4はそれを用いる実workflowであり型の別実装は持たない。H5はH2/H6と同時にQGY handle codecを複製しないための候補で、原典調査で小さい単独callerしかなければそのcallerのworkへ統合できる。逆にH3/H7が大きすぎる場合は**read-only機能だけで親完了にしない**条件で追加workへ分ける。

推奨着手順はH0→H1。その後H2/H3/H7/H8/H9はサービス契約が確定したものから独立着手可能。H4はH3後、H5/H6は原典で確定した実依存後。これは実行並列化の指示ではなく、設計・検証の依存候補。

## ACと全機能の取りこぼし防止

| 要求／親AC | 対応と完了判定の提案 |
|---|---|
| hostserver AC1 機能棚卸し | 本workが機能→H0..H9→実装入口→primary/fixture→試験→未確認の集約表を維持。export名の互換表にはしない。H0/H1終了だけで親T11を完了にしない |
| AC2 共通認証/接続/秘密 | H0/H1が基盤、全serviceが誤用しないことを各workで検証。token/seed/credentialのDebug/エラー/ログ非露出を通常試験へ含める |
| AC3 サービス/意味値 | signon H0/H1、command/program/service-program/messages/PCML H2、SQL/statement/marker/decimal/LOB H3、import/plan H4、QGY H5、spool/netprint H6、IFS H7、DTAQ H8、DDM H9 |
| AC4 副作用/完了/取消/再送 | H1は通信上の不明、H2..H9は操作意味上の完了/部分失敗を所有。自動reconnect/retryの共通実装で操作を再送しない |
| AC5 予算/秘密/異常 | H0はframe/codec countと確保境界、H1は受信/保持/時間、各serviceは行/一覧/LOB/継続・保持結果を制限。既存SCS予算は後段のみで取得時の上限を代替しない |
| AC6 live | rootがservice別に実施。匿名属性照会、認証、read、変更を別receiptへ。未確認/条件不足も機能の所在とともに集約 |
| AC7 両OS/compiled/引継ぎ | 各workのRust通常試験＋compiled利用入口を両OSで検証。全体のhostserver統合と利用側T7/T13への契約handoffは本workで集約 |
| 親AC7 公開API/認可 | T11はtyped libraryのservice境界・入力/秘密/結果と認可に必要な操作分類を提供。HTTP/WS/MCPのprincipal検査/露出検査は親T13。T11単独で親AC7全体完了を宣言しない |
| 親AC8 所有/信頼設定/秘密 | H0/H1は明示的に渡された資格情報の利用寿命のみ。保存/暗号化/設定参照は親T7、principal/owner/trusted-config認可はT13。hostログインの成功をアプリ認可へ読み替えない |
| 親AC11 原典/実機 | 全子workがroot primaryの版/class/method/数値ownerと判断を参照し、矛盾/未確認を明示。本workが原典表現持込み無し・機能coverageを最終集約 |

## TN Session/transport、server authとの重複を避ける境界案

1. **TCP/TLS機構と端末Sessionを分ける。** 既存base keepaliveはpure引数検証だけ（`crates/base/src/tcp_keepalive.rs:63`）。TN engineはsocket-free（`crates/tn5250/src/telnet/engine.rs:70`）。H1はhostserver client I/Oの実consumerを作る。TNのTelnet framing/Session/trace/PrinterSession/GUIは取り込まない。
2. **共有transport crate化は今決め打ちしない。** TN Session側に実callerが無い現状で巨大generic抽象を作らず、H1で機構/責務を明示する。後続T10が同じ実要件を確認した時、独立下位ownerへ抽出するか各protocol固有ownerへ残すかを別architecture判断にする。hostserver↔TN依存は作らない。TLSの証明書/名前検証方針は両者で矛盾させず、secret/永続設定はT7/T13から明示値を受ける。
3. **credential計算とホスト接続とアプリ認証を分ける。** H0のSourceに基づくadmission/計算はhostserver側。TN既存AuthRequest/complete_authはsubstitute外部受渡しで計算ownerではない（engine.rs:33/:202）。同じ計算になる証拠無しでhostserverをTNのcrypto袋にしない。serverのadmin/user/API token/Cookie/ownerはホストuserid/passwordとは別ownerで、H0の成功をアプリ認証へ流用しない。
4. **close/cancelと認可判断を混ぜない。** client libraryは処理/接続/handleの寿命を保持し、T13はprincipalの許可・所有・request取消を実operationへ結線。T13からの取消が副作用完了を取り消せるとは約束しない。H2..H9はT13が誤認しない結果境界を返す。
5. **spool→SCSの既存ownerを維持。** H6が取得・CCSID/job境界を所有、`crates/scs/src/decoder.rs:47`が全job復号、`spool_html.rs:76`がHTML制限を所有。TN PrinterSessionを経由しない。PDF/印刷/native UIは既存親T5/T13/T14の範囲を勝手に引き取らない。

## 子work確定前の不足（未完researchと区別）

これらは現在資料の矛盾ではなく、researchが明示している未完事項を分割の依存へ変換したもの。

- H0/H1: F6の「level4数値観測前」はF9の観測追加後も残る。F9で確定したUTF8/PBKDF2部分と、未確定の動的返答/admission/未知level/情報保持方針をrootが分けてdesignへ渡す必要がある。F7だけでMFA/TLS/認証を完了にはできない。
- H1/H9: 共通20byte frameの適用service、seed/開始/相関/複数返答/closeとDDMの例外を確定する。F11の5service constructorが全service transport共通化を保証するものではない。
- H2/H5/H6/H4: QGY、spool一覧、planが実際にprogram呼出しを共有するか未確定。現段階で無条件の依存/重複実装を固定しない。
- H3/H7: serviceごとのwire CCSID、純DBCS、文字長、Unicode unit、LOB/offset、decimal/date/time/Nullの範囲と部分結果の寿命。既存EBCDIC一括codecの置換/NEL処理をservice固有strict契約とみなさない。
- 全work: ライブラリのclient I/O契約、資源の単位・寿命・default、失敗後再利用、各操作のlive専用資産・cleanup可能性。root primaryから確定後、各子workで具体的AC/試験にする。

本案は機能coverageとownerの候補であり、各serviceの未読protocolを実装可能と認定したものではない。追加内部参照は指定3資料＋親tasksとAC定義。新コード・API互換層・状態更新は無し。
