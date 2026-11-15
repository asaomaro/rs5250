# 決定記録

## D1: 親T10の最初にwire境界を独立workで完了させる

- 背景: ユーザーは全移行とNode排除をautonomousで継続し、各task commit後に止まらず次へ進むよう指示している。pure base/EBCDIC/SCSは0dfed57でlocal deliver済み
- 決定: 次は親T10のうちtelnet/GDS/端末申告/起動と補助語彙をfull × autonomousで調査・設計・実装する。新しいUIを作らず、画面/完全Session/transport/traceは別の未完了として残す
- 理由 / 代替案: 表示とプリンターの両方が利用する独立seamで、保存契約と交渉の観測を単独で検証できる。全TN5250を未特定のまま一度に逐語移植しない
- 影響: 既存branchでtask別local commitを続ける。親T10自体はこのsliceだけで完了にせず、追加research/designと対抗レビューを行う。charterは存在しない。人間ゲートはユーザーの自律指示に従い置かない


## D2: 交渉成立/解除とSB制御はACSへ寄せ、情報損失は独立例外にする

- 背景: research F3の実ACS3070観測行と別DataStream経路で、原版の片方向成立・sticky flags・重複応答とECHO非対応が矛盾した。F4の265frameでは原版のSB全破棄も異なった
- 決定: Rustは対応option各方向の合意を管理し、重複抑止/解除を実装、両方向BINARY/EORでrecordモードへ移る。SB途中NOP/EOR/SBは継続、途中option交渉も処理して戻る。原版コメント/過去の判断にあった同chunk未交渉EORだけraw扱いする例外も撤回し、NVTのchunk境界を保つ
- 理由 / 代替案: ACSの直読と独立実測が上位。交渉無しreplayの都合はrawを推測する根拠にしない。replayの既知状態は後続の明示adapterで扱う
- 例外: ACSが通常データ中のIAC GA/未知commandの直後のBを捨てる挙動は、GA/123双方とNOP対照で実測した情報損失。Rustは単独の未知IAC commandを消費するだけにして次のdataを保つ。期待値をACS全部コピーせず例外を修正目標へ明記する
- 影響: 原版fixtureと独立ACS目標を別保存する。ACS state番号やコード表現を写さず、必要な二方向合意/未完SBという事実から自分のRust表現を設計する

## D3: I/Oと実時間を所有しないイベント駆動のwire engineを選ぶ

- 背景: 原版はTransport callback/Promise/Math.random/cryptoに依存し、認証待ちのclose後event、同期throwによるpause残留、NVT handler再入のbyte欠落を実測した
- 決定: 純粋wire engineはfeed→所有event列、認証要求→明示tokenによる完了、close/send失敗/取消を入力にする。実socket/時計/乱数/代替パスワード計算はcallerが持つ。close/資源超過後は全buffer/待機を解放し、遅延完了や追加受信でeventを出さない
- 理由 / 代替案: callbackを直訳してlock中に外部計算/送信を呼ぶ形は再入・所有・秘密の境界を複雑にする。owned eventを返せば処理完了後にcallerが順に送出できる。async runtimeをpure libraryへ強制しない
- 影響: JS callback順序/live参照・任意number/shapeをRustの同一呼出表現とはしない。保存観測/FFIの後続へ残し、通常typedのbytes/順序/状態は比較する。否定・取消・資源・closeの明示差をdesign/独立目標で固定する


## D4: cleartextを原版由来の明示拡張として残し、通常の暗号化経路と区別する

- 背景: 原版TelnetOptionsはpasswordSubstitute無しでplaintextを送る。ACS GUIの通常bypassはencryptedで、合成ssoType3では非ASCIIのCipher/Charset paddingと?化が混じり、host認証を確認した値ではない（research F7）
- 決定: Rustの既定は認証無し。認証はSubstituteとLegacyCleartextを明示enumで分け、通常callerはSubstituteを選ぶ。LegacyCleartextは~~原版のtrim/validation/env escaping/低byte化を保存する~~（D22でUSERのuppercase後length/全unitと低8bit後escapeを補正）passwordのcodepoint先頭unitという明示拡張で、ACSの通常機能やUnicode認証互換とは主張しない。実host比較では認証を行わない
- 理由 / 代替案: ACSの暗号化をdefaultとする事実を、任意callbackの不在によるimplicit cleartextへ置き換えないため。一方、原版の明示的なcleartext機能を削除するユーザー指示は無い。Cipher/Charsetの情報損失を逐語模倣しない
- 影響: 非ASCII cleartextのhost結果は未確認として残す。TS互換adapter/hostserver計算は親T11/T13の責務。設定・秘密値をログ/Debugへ露出しない


## D5: 致命的な受信失敗と状態を保持する操作拒否を分ける

- 背景: design独立点検round1で、末尾の全errorで閉じるという表現がStaleAuthの現待機保持と矛盾した
- 決定: feed/正token complete内のsize・encoding failureだけを致命的とし、StaleAuth/純粋送信生成の拒否は現状態を保持する。実送信失敗はcallerのsend_failed、timeout/cancelはFailedまたはcloseで明示する
- 理由 / 代替案: 別接続の古いtokenが正しい接続を閉じることも、実送信失敗後に受信だけ継続することも避けるため
- 影響: designのエラー処理節を具体化し、各分類の不変条件を独立試験にする


## D6: 交渉解除境界の所属とraw設定の総予算を確定する

- 背景: 設計対抗レビューでshould2件。mode解除前のrecordが後続へ混ざる余地と、owned UserVar.rawの保持総量が未定義だった。rootがACSの実NVT/DS/PSで空/完全/途中headerを別JVM2回測り、途中の場合だけNVT Bが0字となる情報損失を確認した
- 決定: record→NVTで全bufferが完全GDS列なら各Recordをcontrol返信より前に確定し、途中/不正ならProtocolErrorで閉じる。もう片方が成立していれば通常のrecord modeを維持する。raw設定は独立のmax_config_raw_bytes=1MiBで、全変数/value共存/非要求もconstructor受理前に数える
- 理由 / 代替案: 既知modeで完全なGDSを保持できるのに捨てず、未完を新modeの本文/次recordへ混ぜたりACS同様に黙ってBを失わないため。caller-owned Vecの初期確保を予算で防いだという主張はしない
- 影響: 双方に独立の境界試験を追加する。受信/complete内のmode ProtocolErrorはD5の致命的分類に入れる。対抗レビューの修正後再点検で確認する

## D7: ENV seedと未知名suffixの情報保持例外を独立実測で裏づける

- 背景: 原版はIBMRSEEDの8byteをまとめてskipし、他の変数名を完全一致にしている。rootの追加EnvironmentEdgesで、制御seed2例のphantom VARとprefix2例のsuffix欠落を実ACS別JVM2回で確認した
- 決定: この2つの原版の情報保持策をRustにも残し、ACS一般則へ無条件に戻さない。原版観測とACS観測を別保存し、修正目標で出所を結ぶ
- 理由 / 代替案: ACSが実際に情報を捨てる場合の例外に該当するため。正常な実機の2交渉系列ではいずれも全122byte一致した事実とも区別する
- 影響: designのenvironment規則を明文化し、oracle/独立目標へ各反例を含める


## D8: 上位構造を追加し、pure stateとcallerの責務を固定する

- 背景: design doccheckはround1のエラー分類1件をD5で修正しround2は0件。ユーザー指定の対抗レビューはshould2件をD6で修正し再点検0件。複数module/状態機械/認証とI/Oの所有境界がある
- 決定: designを承認しarchitectureを挟む。D6のmode境界は独立期待値であり、ACSがProtocolErrorを返したという主張にしない。実測はBの表示損失という証拠に限定する
- 理由 / 代替案: tasks前に予算・状態・秘密・認証token・caller dispatchの所有を一度だけ上位構造で固定し、各実装taskで異なる解釈へ分かれないようにするため
- 影響: 原版/ACS/新しい安全境界という3種類の出所を保持し、各taskのアンカーと独立点検を経てlocal commitする


## D9: 10taskを直列消化し最終確認だけtestへ残す

- 背景: 単一crateのmodel/limits/contractsを共有するwire sliceで、各段階を独立commitできる一方、並行だと公開型と期待値が競合する
- 決定: subtask splitせずT1〜T9をcodingで直列に行う。T10は製品差分の無い最終両OS/Nodeなし/実機確認としてtest工程で消化し、coding承認時に未チェックで残す
- 理由 / 代替案: 1taskの検証可能な変更を保ち、型を複製したり未完了の統合を完了へ混ぜないため
- 影響: codingのtaskcheck分母はT1〜T9。全task後のcrossと最終test/review/deliverは別に行い、各task commit後も継続する


## D10: 独立点検の作者修正とタスク対象表記を記録する

- 背景: architecture doccheck start直後・委譲前にrootが図のNVT→ebcdic矢印をstartup→ebcdicへ38byte作者訂正した。点検者へ最新artifactを明示し、その内容に対して0件を受領したため、report時の差分注意は指摘を直してから件数を0へ変えたものではない
- 決定: この経緯を明記してartifactの根拠を保つ。tasks独立点検round1のnit1（T7の.rsと次srcパスの連結）は正式report後に区切りを訂正し、再点検する
- 理由 / 代替案: 自動注意を隠さず、作者の提出前訂正と独立点検の指摘を混同しないため
- 影響: architectureの点検数/指摘数は実際の別context0件を保持。製品仕様・実装アンカー内容・依存・ACの変更は無い


## D11: tasks点検上限で残った表記nitを修正し最終reviewへ引き継ぐ

- 背景: tasks round2でrootの区切り訂正に伴うbacktick不対称nit1を受領した。2round上限に達したため再委譲を繰り返さない
- 決定: 正式report後にT7対象行を最小限書き直し、全行のinline backtick対称とcoverage strictをrootで確認して承認へ進む
- 理由 / 代替案: 対象/依存/ACは不変の表記修正であり、上限を避けて別id点検を起こさないため
- 影響: tasks独立指摘は計nit2として記録。最終reviewで対象行の読解も確認する。製品未実装/未検証の完了へ読み替えない


## D12: UTF16 wireとIAC escapeの情報保持を追加実測する

- 背景: T1でterminal/device/associatedの補助文字・孤立unit・FFFFを実ACS別JVM2回測った。補助文字のwireは全UTF16unitの低byteで、原版terminal/deviceのfor-of先頭unitだけとは異なった。FFFFを含むACS返信はpayload FFがescapeされなかった
- 決定: design通り通常fieldは全UTF16unitを低8bitへ写す一方、SB payloadのIAC二重化を行う。Raw FF返信を別の実ACS receiverへ当てるとsubneg受理0、FFを二重化した版では1になり、3field・別JVM2回で同じだった。このACSの情報損失には合わせない
- 理由 / 代替案: ACSの文字反復という事実と、transportで情報が失われる欠陥を分離するため。LegacyCleartextの原版拡張とは別の通常fieldである
- 影響: acs-utf16-wire-observationsへ数値と対照を保存し、T1独立目標へ対応する。新しい外部クラス探索ではなくresearch A1/A2の既知メソッドの予定された追加合成観測で、codingの未計画探索は0を維持する


## D13: plain retryの数値suffixは原版のbinary64書式を保つ

- 背景: T1の既知アンカーA2 nextDeviceNameを直読し、末尾数字はNumberでbinary64へ変換し+1後にString化していると確認した。長い数字suffixも通常typed UTF16入力で、整数の厳密な繰上げとは結果が異なる
- 決定: 固定版ryu-js=1.0.3をtn5250の通常依存に追加して原版ECMAScript数値書式を再現する。ASCII数字のbinary64 parse/+1・桁幅padを保持する。helperはWireLimitsで入力/出力unit数を検査してResultを返す
- 理由 / 代替案: 同版は既存SCSで採用済みのpure Rust依存でありNodeを要求しない。型内入力をJS-onlyへ移したり任意精度整数に変えて互換差を隠さない
- 影響: design/architectureの依存表現を更新し、T4で依存とhelperを同時実装する（T2時点での未使用依存はD16により遅延）。T1は長いsuffix/Infinity/改行境界の原版値を追加する。既知アンカーの読解でunplanned_lookups=0


## D14: 原版例外と採取器故障を分離して契約分類を確定する

- 背景: rootのT1点検でrestore/projectが原版catchへ入る箇所と、+0/-0のincludes一致、mixed writerのu8範囲外、zero geometry、短seedの分類に誤りがあった
- 決定: 復元はobserve外、投影/serializerは原版callのcatch後へ分ける。nested採取器故障もOracleFailureで貫通させる。通常u16境界を独立採取し、型内不正geometryと認証欠損は意図した差へ置く
- 理由 / 代替案: 採取器故障を元実装の挙動に見せず、正常typed入力をJS-onlyへ移して比較量を減らさないため
- 影響: 旧6,412件のoriginal outcomeは維持し、追加16件で6,428件へ再凍結。作者の2採取に加えroot別2採取/指紋/tag/別framing digest/CLI拒否と採取器2変異を確認。Rustの合格件数として数えない


## D15: T2は利用可能な共通予算と文字APIだけを公開する

- 背景: T2完了時点ではengine/認証ownerをまだ実装しないが、raw文字とchecked予算は後続pure helperとcallerからも独立して利用できる
- 決定: limits::Budgetとtext helperを責務付きの公開pure APIとして整備する。AuthMode/Token/EventはT6/T7の実利用時に追加し、未使用のengine stubや広いdead_code抑制を置かない
- 理由 / 代替案: 基盤taskを単独で利用・検証可能にしながら、未完成状態機械を先に公開しないため
- 影響: designの内部textという表現を公開textへ訂正。T2の対象と依存関係は不変であり、各関数も明示limits/UTF16の保持を守る


## D16: manifest依存は実consumerができるtaskで追加する

- 背景: T2の共通型/文字/予算ではebcdicとryu-jsをまだ使わず、Rust1.100のunused_dependencies警告が出た
- 決定: T2はbaseのみを依存とし、ryu-jsはT4のplain helper、ebcdicはT5のstartup codecと同時にmanifest/lockへ加える。T4/T5の対象へCargoファイルを明示する
- 理由 / 代替案: 意味のないimportやdummy codec処理、警告抑制で未来の依存を既成事実にしない。完成時の構造/Node非依存は不変
- 影響: T2の依存追加順を最小限訂正。T4/T5はこの時点で事前に対象を補足し、未計画探索ではない。unplanned_lookups=0


## D17: T3の試験補助は型外数値を拒否し保存bitを比較する

- 背景: rootのT3点検でu64::MAXをf64化した上限比較が2^64を誤受理して飽和castする問題を発見した。全保存値の二重tag展開も比較に不要な全graph複製を生んでいた
- 決定: 型変換は2^64未満の厳密整数/非負/非負零を先行検査する。JSON整数/floatの表現差だけIEEE bitで正規化して再帰比較し、raw UTF16・RLE構造・undefined・NaN payloadの区別を保つ
- 理由 / 代替案: test harnessの暗黙castや値の正規化によって、製品の誤差をgolden一致に見せないため。比較対象を減らすことで高速化しない
- 影響: 全normal5,659件と往復照合の意味を維持し、rootの両OS試験でも再成功。T3の製品再生はprotocol1,462/AID293件で、全wire製品の合格という意味ではない。unplanned_lookups=0


## D18: T4の動的申告と採番にも予算の先行検査と失敗原子性を適用する

- 背景: designのprinter_declarationには入力modelを保持する動的領域があるがlimits引数が無く、can_retryもbounded plain helperの拒否を表せる型が未指定だった
- 決定: printer_declarationはlimitsを受けたResultとし、入力/出力tableの文字/raw/件数を確保前に確認する。can_retryもResult<bool>を返す。nextは出力/uppercase検査後にだけ小さな採番状態とlastを更新する
- 理由 / 代替案: 型内の長いmodelを無上限に複製したり、予算拒否を名前の枯渇というfalseへ隠さない。採番だけ進めて失敗させず、同じ状態から再確認できるようにする
- 影響: T4実装前に公開signature/構造を最小限補足。通常fixtureはResultの成功値と比較する。T6/T7 consumerはtyped errorを維持し、実機/ACSがこのRust予算errorを返したとは主張しない。unplanned_lookups=0


## D19: T4の入力検査と派生名の実保持予算を分ける

- 背景: generatorは入力pattern/envだけでなく、先頭2unitから作るsessionと最後の生成名も保持する。元session全文は先行検査後に保持を省ける
- 決定: 入力全文のunit検査と、実際に保持するpattern/env/派生session/lastの総量を分け、破棄済全文を二重加算しない。nextの置換では既存lastから新lastへの差替え後の合計を検査する。必要なimplicit default session Aも保持するなら総量へ含める
- 理由 / 代替案: 動的に保持する名前を上限外へ逃がさず、逆に保持しない入力を恒久費用にしない。極小budgetで既定値さえ入らない場合もtyped拒否として観測可能にする
- 影響: T4の原子的next/Result getter方針を補足し、T6でoptionsとgeneratorの同じ所有領域を二度課金しない。max_config_text_unitsはlogical保持量でありallocator capacityの上限という主張ではない


## D20: negative roomはconstructorで拒否しmissingと空を分離する

- 背景: frozen correctionsのdevice_newは負roomの設定拒否をcreation境界で期待する。newだけ成功させてnew+nextへ試験操作を読み替えると、configuration failureとfeed中のfatal failureが混ざる
- 決定: constructorで最初の展開に到達するroomを無確保の検証walkerで確認し、負roomをInvalidConfigで拒否する。将来lastの総量によるnext拒否はこのpreflightと別に保つ。providerのNoneとSome(empty)を混同しない
- 理由 / 代替案: 保存済みの独立目標を実装都合で別操作へ置換しない。未知keywordのUnicode uppercaseも無確保で照合し、認識しない文字の展開量を余分な文字予算の拒否へ化けさせない
- 影響: rootはACS実core別JVM2回と原版Node別process2回でUSERN/long-s keyword/5個sharp-s unknown × provider3種 × next3回が一致と確認した（追加9case/27name、既存frozen6,495caseには含めない）。原版helperの改行4種×配置2種も別process2回採り、いずれも入力末尾へ2追加を確認。T4試験の独立追加根拠とする


## D21: 独立JSON目標はfloat_roundtripで元のbinary64へ戻す

- 背景: ACS device目標の0.9999999999999999を既定serde_json parserが1.0として読み、正しいrange検査に拒否された。データや製品のrangeを緩める問題ではない
- 決定: dev serde_jsonにfloat_roundtripを有効化する。元の小数が意味するIEEE bitsとstrict rangeを維持し、clamp/1未満の近似値へのgolden変更をしない。T8のdev JSON probeにも同じfeatureを適用する
- 理由 / 代替案: rootもworkspaceと同じlocked serde_json1.0.154の隔離crateを作り、既定/feature有効をそれぞれ別process2回実行した。既定は3ff0000000000000、有効時は標準str::parseと同じ3fefffffffffffffだった。観測条件と自作harnessはjson-float-observationsへ保存
- 影響: test/dev JSON入口の精度を明示し、normal runtimeはbase/ryu-jsのみのまま。全normal5,659件のtag往復とnative範囲検査を維持する。codingの未計画外部探索ではなくT4保存目標の予定内照合


## D22: USERのuppercase後制限と低byte制御値の情報保持を実測に合わせる

- 背景: actual ACSのconstructor/public receiveを別JVM2回、原版を別Node2回測った。5個sharp-sはuppercase後10unitで有効、6個は12unitとなりACSはNoAuthだが原版は送った。ACS insertUserは全UTF16unitをlow8へ写す一方、00/01/03/FFをrawで出した。旧TSも高unitのescape判定をlow8化前に行い、U3000等の00 aliasやU01FFのFF aliasをescapeしなかった
- 決定: D4の原版validation/escapingをそのまま保つという範囲を取り消す。両authのUSERはJava trim→uppercase後に10unitを検査し、内部spaceは維持、全unit low8後にENV escapeする。Legacy passwordの先頭codepoint unitという明示拡張だけは維持し、こちらもlow8後にENV escape、最終SBでFF二重化する
- 理由 / 代替案: USERの原版6sharp-s送信は実ACSの上限と食い違う。実受信側ACS2回でもUSER/Legacy passwordのraw FF alias frameは配送0、修正版は1だった。制御byteの値をdelimiterへ化けさせず、未知VAR USER名の最後を落とすACS側の挙動にも合わせない（D7の完全名保持）
- 影響: USER15caseはactual source field/constructorという異なる段を区別して保存し、receiverはSB配送だけ・実ホスト認証未確認と明記。Legacy password5caseも旧値/独立targetを保存し、補助面の先頭unitという旧拡張は保つ。最初の自作protected handler長さ誤りは除外しpublic receiveで取り直した。ACSのproprietary CipherをRustへ写してはいない

## D23: frozen原版の旧値を保ったまま分類を上書きし、誤った独立目標を訂正する

- 背景: T6でenvironment-wire:74のUSER=U3000,u,U3000が旧wireのraw00を露呈した。旧scopeはoriginal_replayだった。またT1作成者がenv-edge-0のunknown IBMRSEED名範囲に含むbyte16を誤って独立goalから落としていたと検出した
- 決定: 元fixtures/oracle/旧outcomeは一切変更せず、scope-overrides.jsonへ74だけeffective intentional_correctionを置く。actual nativeが旧値と異なり独立targetと同じという両assertで全79caseを維持する。独立correctionsのenv-edge-0は誤ったbyte16欠落を取り消し、元name範囲から16を保つ正しい1caseへ修正する
- 理由 / 代替案: 未確認のままgoldenへ合わせたり、旧projectionへ加工してnormal一致と報告しない。rootも原版answerEnvSendを別Node2回直接実行し、修正後の全frameが一致すると確認した。8byte skipはscannerの次位置だけであり、既に走査したunknown name範囲を短くする規則ではない
- 影響: source snapshot6428件/旧original5659件の観測は不変、effective literal比較は5658件＋新しい意図差1件。T1の6495独立case/check数は不変だがgoal1byteだけ訂正。既存UTF16 correction6scenarioも全てexplicit targetへ比較し、associated3は旧値一致・device/custom3は修正版と照合する。T6 targetへcontracts追加を明示し、unplanned_lookups=0

## D24: inactiveなdevice envは量だけ検査して保持しない

- 背景: device_name=Noneならgeneratorもdefault sessionも使わず、原版もdevice envのproviderを呼ばない
- 決定: input全unitは先行検査するが、unused envはdropしstart/randomのsemantic検証はgeneratorを作る場合だけ共通ownerで行う。本体/生成器の所有を分けて同じ文字を二度課金せず、外部占有量を生成名のheadroomへ反映する
- 理由 / 代替案: 使用しない設定を理由に無名DEVNAMEを拒否せず、逆に未要求の巨大入力を資源検査から免除しない。応答拒否はprivate checkpointを戻し、採番/currentを成功時だけ残す
- 影響: 同じinactive/active境界を試験し、T7 engineはcallback無しでplan/providerを使う。最終SB framingはT7所有だがT6もFF二重化とframing overhead込みの自身のreply予算を検査する


## D25: Failed SUBSPWはVALUE印を残すという実測でT1の誤goalを取り消す

- 背景: rootの追加一次照合で、T1 goalのname-only SUBSPWとT6のVALUE省略がdesignの既知空値VALUE規則に反していると判明した。原版finish(null)もprefix/VALUEを残す。ACS insertVariableもprefixを先に書き、case21計算失敗で値だけ書かない
- 決定: 旧goalの~~FailedはnameだけでVALUEを省く~~を破棄し、VALUE1付き空値へ訂正する。client seedの明示・plaintext fallback禁止・lifecycle規則は不変。Provider.has_valueの特例を撤去し、既知rowは一律VALUEを付ける
- 理由 / 代替案: rootはactual ACS public receiveでserverSeed欠落/clientSeed欠落という2経路を別JVM2回測り、両方の完全frameがVALUE1付きだった。原版もserverSeed無し/Promise拒否の別2経路を別Node2回確認した。資料はacs-auth-failure-observationsと自作harnessで、実ホスト認証は行っていない
- 影響: T1 correctionsはauth-failed-never-plaintextの1byteとdescriptionだけを訂正する。T6一次taskcheck0件・修正前両OS40試験成功は誤goalを見落としたため、それを最終合格にはしない。修正後に両OS・追加回帰・VALUE省略の正しい変異を確認し、独立taskcheck round2へ出す。作者が誤goalへ合わせた最初のmutationは妥当な回帰固定とは数え直さない


## D26: engineの初期装置名と比較時のSend境界を明示する

- 背景: 原版TelnetLayer.deviceNameはlast未生成時に設定済みpatternを返す。T6 PreparedOptionsのgetterは生成済みlastだけであり、役割が違う。また独立安全goalの一部は隣接control返信を1つのSendへ束ねているが原版logはtransport.send単位である
- 決定: PreparedOptionsのlast getterを変えずprivate configured-name参照を加え、engineではlast.or(configured)を返す。製品eventはframeごとに返し、event予算も実際の件数を数える。既存の独立goalに限り比較時に隣接Sendをcoalesceし、その投影を明記する
- 理由 / 代替案: 初期装置名の通常replayを変更せず、下位型の意味も維持する。coalesceでdata/Record/Authを越えたりbytesを変えたりせず、原版ordered logはframeごとの無加工比較を保つ。投影を資源/event件数の検証の代わりにしない
- 影響: T7 public getterの補足と試験比較の限定だけで、凍結snapshotの旧eventやscopeを変更しない。実event件数と予算は別の直接assertで確認する。予定内A1読解の明確化でunplanned_lookups=0


## D27: 原版非同期logのcaller観測点とRust完了後状態を分けて検査する

- 背景: 原版のPromise resolve/reject呼出し直後のgetterはmicrotask実行前を観測し、Rust complete_authの戻り時点とは異なる。原版transport-closeもpure engineが持つtransport実体の出力ではない
- 決定: 通常replay driverはresolve/reject直前状態をcaller観測点として明示記録し、39観測点を件数で固定する。返したイベントはframe/順序/byteを加工せず比較し、Rust完了後のgetterとframe件数も別の直接試験を置く。closeのlogはcallerがtransportを閉じる操作としてdriverが記録する
- 理由 / 代替案: Promiseと同期APIの異なる完了時点を同一視して製品の完了を遅延させたり、wireを旧値へ加工しない。caller側logを新しいWireEvent種類として製品へ足さない
- 影響: 通常1,451 traceは対応する操作/観測点の互換試験であり、Node callback実行機構のRustへの再現という主張ではない。D26の隣接Send投影は独立goalだけに限定し、原版frame比較には適用しない


## D28: 検証probeの成功JSONと固定失敗の出力先を明確にする

- 背景: designはJSON stdin/outと書く一方、architectureの結果/失敗の文は両方stderrとも読めた。private実機wrapperが内容をmemory比較するには機械可読成功結果が必要である
- 決定: 明示起動する検証exampleの成功は1JSONだけstdout、失敗は固定の内容なしstderrと非zeroで返す。入力/schema/出力予算の拒否ではstdoutを空にし、入力値やparser errorを転載しない。全入力/操作/全出力の上限は不変
- 理由 / 代替案: 正常libraryの診断出力と検証commandの明示的なprotocol出力を混ぜない。全traceの巨大Valueを先に蓄えず、serialization前の予算とbounded出力writerで途中成功の露出も防ぐ
- 影響: T8の試験用schema/失敗試験とprivate pipeのcontractを補足する。正常製品へJSON依存・network・secret読取・新しいMCP surfaceは追加しない


## D29: probeはjobsと厳密なfamily schemaで検証操作を閉じる

- 背景: design/architectureは入力/操作/出力上限と6familyを指定しているが具体JSON形はT8へ委ねている
- 決定: rootは{jobs:[...]}、family=protocol/device/declaration/startup/nvt/engineを採用する。全jobs+device/engine stepsを合計65536以内にし、raw文字/byteは整数配列、unknown key/type/rangeを拒否。検証probeのlimitsは既定値以下への縮小だけとする。device start_indexもdesignの0..9、entropyはfiniteな0以上1未満へschemaを閉じる。engine tokenは内部保持し、JSON上は要求発生順の0-based indexだけ参照する
- 理由 / 代替案: public型そのもののserializable tokenを導入せず、fixture用参照を明確に隔離する。libraryのtyped Errは正常な検証結果のerror object、schema/parser/入力・出力予算違反は全job拒否の固定stderr+exit1として区別する。巨大な全結果Valueを先にためず最終成功時だけbounded JSONをstdoutへ出す
- 影響: T8の明示検証commandだけの閉じたschemaで、製品API/正常limits可変性/FFI方式を制限しない。未使用envに無効semanticを許すD24等のtyped API全入力域をprobeだけで複製したとは主張しない。実機wrapperは6family中engineだけをpipeで使い、response/record本文を出力・保存しない


## D30: 公開文書と親台帳をpure wireの範囲に同期する

- 背景: T8までの実装/両OS/実機replayを他の利用側が再実行でき、残る親T10と混同しない文書が必要である
- 決定: contracts READMEと互換性文書に公開owner/limits/認証とdispatch/差分分類/再採取/Nodeなし・Windowsの手順を記す。親に未完了T10-1を追加し、最終test/review/deliverまで未完了を維持する。rootの文書読解で低byte化/ENV escape/最終IACという別段階をfield別に明記した
- 理由 / 代替案: 通常fieldにもENV escapeするという曖昧な説明を避け、Legacy passwordの先頭codepoint unitという明示拡張を保持する。6,495独立case/36,358propertyは保存goal件数であり全件合格数へ置換しない。初回taskcheck0後のroot文書明確化を独立指摘件数へ混ぜない
- 影響: 製品code/APIや固定fixtureに変更なし。T9は文書内6family例/内部リンク/再採取fingerprint/SHA/依存treeを検証し、最終workspace/native/liveのT10へ進む。親の全体coding/test/deliverは承認しない


## D31: T10のWindows native focus失敗を未合格として保持し、入力desktopの復帰を待つ

- 背景: round1の全workspace Linux141/Windows140・両OS compiled26本・Linux native5＋SCS4case/84step・Windows native5/helper2は成功したが、Windows SCS main-focusがnative_document_focus_failedで失敗した。raw出力をtest-resultへ先に保存し、test sent_back→coding承認取消→coding再開をCLIで記録した
- 決定: rootは入力desktop/スクリーンセーバー状態をprimary Win32 APIで調べ、active sessionだが入力先Screen-saver、foreground無し、running=true/secure=falseを確認した。設定/製品/検証のassertは変更せず、通常desktopへの環境復帰が確認できるまでWindows SCSを未合格に保つ。コード不変のcoding完了とtest合格は別に扱い、testは保留のまま独立なlive測定を続ける
- 理由 / 代替案: OpenInputDesktop/GetUserObjectInformationで入力先を読み、SPI_GETSCREENSAVERRUNNING/SECUREはGETだけを使った。native mouse move、専用threadの一時desktop切替と非secure Screen-saver上の可視windowへのWM_CLOSEでもDefaultへ戻らなかった。lock/セキュリティ設定の変更やassertの弱化、skip/passへの置換は行わない。rootはWindows側の解除操作をユーザーへ依頼した
- 影響: T10/AC6は未完了、最終review/deliverも未実施。製品差分が無いため新しいcoding task/taskcheckを作らず、既存9task/crossの完了は維持する。外部APIの確認はtest環境調査であり実装アンカーの探索追加ではない。実装unplanned_lookups=0、test差し戻しは1回として記録する

参考（rootが原文を確認）: [OpenInputDesktop](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-openinputdesktop)、[GetUserObjectInformationW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getuserobjectinformationw)、[SystemParametersInfoW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-systemparametersinfow)、[SetThreadDesktop](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setthreaddesktop)、[DefScreenSaverProc](https://learn.microsoft.com/en-us/windows/win32/api/scrnsave/nf-scrnsave-defscreensaverproc)


## D32: 丸め済み1ch viewportの乗算をnative検証の座標正典にしない

- 背景: Windows default desktop復帰後にmain-verify-11で例外を観測。outside診断ではforegroundの一時不成立もあり、GUI実行中の別tool操作を避けて再測定したところraw-paint-verify-0のpaint_positionを再現した。x240の実座標1715.390625に対し、丸め済みSVG幅7.140625の240倍は1713.75、差1.640625で許容1.6を超えた
- 決定: T9-1を追加し、位置/桁領域の期待幅を独立したCSS ch基準要素から直接測る。実viewportに依存する中心/縦位置の測定は維持し、許容値を広げない。基準要素は非表示/flow外で測定直後finallyで除去する
- 理由 / 代替案: 別runの1000ch span/240ch span/Canvas zero advanceが7.1474609375という同じ字送りを与え、240ch実座標と完全一致した。製品HTMLのleft:240chは正しく、丸め済み1ch DOM幅の乗算が誤基準だった。単一taskの既存確認では見えなかったDPR2環境の測定系欠陥で、glyphを動かして既存assertへ合わせない
- 影響: shared probeだけを修正し両OS4case/84stepと実位置ずれ変異を検証・独立点検・local commitしてからT10へ戻る。T10 round2の失敗と診断試行は残し、全体testは未合格を維持する。既知A8のnative検証対象へ追加taskを明記し、実装unplanned_lookups=0を維持する


## D33: Windows controllerの前面化をowned windowへの初期native入力で検証する

- 背景: default desktop復帰後も、SetForegroundWindow成功0/foreground owned0なのにdocument.hasFocus trueの診断を観測した。別runはdocument_focusで失敗し、現foreground process typeはbrowserだった。OS前面化には制約があり、Page.bringToFrontとdocumentだけでは実入力先を保証できない
- 決定: T9-2でfixture最初の一度、所有PID/既知HWND/クライアント内の空白/WindowFromPointのroot一致を確かめたnative mouse down/upを試す。SendInputの正常挿入数と既存のOS foreground/document focusを検査し、入力対象が所有windowでなければ拒否する。OS設定変更やfocus判定緩和は行わない
- 理由 / 代替案: 異なるforeground processや画面タイトル/本文を記録せず、実入力先そのものを検査する。カーソルはfixtureが終わり、利用者が途中で動かしていない場合だけ元へ戻す。ボタン押下中は開始せず、部分挿入では解放を試み、外部windowへクリックしない
- 影響: 製品Tauri/UI/Rust coreを変更せず、Windows検証controllerとguard試験だけを追加する。shared probeのtrusted event/OS foreground/document focusの条件を維持し、全4case84step・guard/失敗経路・独立点検・local commit後にT10へ戻る。元mainverify11の具体codeは未確定のまま記録する

root確認: [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)、[SetWindowPos](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowpos)、[WindowFromPoint](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-windowfrompoint)、[ClientToScreen](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-clienttoscreen)


## D34: local-onlyでwire workを着地し全体の残作業へ続ける

- 背景: 最終test302項目成功・review指摘0・walkthroughが揃い、親T10-1へ完了根拠を同期できる
- 決定: task別local commitを保持したまま工程記録をlocal commitする。ユーザー指示に従い中間push/PRを行わず、個別workの完了で停止しない
- 理由 / 代替案: remote無し、ローカルbranchはfeature/native-server-foundationのみでdefault比較は取得不能のため省略。tracker:noneでticket検査は対象外、backlogディレクトリ無し。タスクの途中commitは同workの実装であり、別workによる既着地の事後計上ではない。変更規模はwork開始基点0dfed57から全task commit累積で数え、.aidevを除外する
- 影響: 親T10-1だけ完了、完全Session/画面/transport/trace/PrinterSession/UIは未完了。macOS実機・IME/印刷等の穴はtest-result/互換文書へ保持。次workのrequirements/researchへ直ちに進む

## D35: 旧Node互換の採用判断を新規ユーザー方針で置き換える
- 背景: 2026-11-15ユーザー指示で、旧Node版互換・本体内移行は不要、新規利用者向けでよいと確定した
- 決定: 本workの旧公開API/JS型/保存形式/旧Vue bootstrapへの一致を要求した判断は撤回する。最新native仕様と検証は `20261115-native-fresh-install` のdesign/decisions/task-resultsを参照する
- 理由 / 代替案: 最新のユーザー方針が過去判断に優先する。ACS/実機のwire・文字変換・印字と安全の事実は維持するが、旧表現を受理するadapterや自動移行を本体へ残す根拠にはしない
- 影響: ここまでの検証件数と観測は当時の履歴として残す。現行API/通常試験/GUIの合格をこの旧件数だけで主張しない。必要なconverterは別プログラムであり今回は作らない
