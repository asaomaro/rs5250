# 設計対抗レビュー

CHECK: findings
FINDINGS: 2

対象は本workのrequirements/research/design/decisions、内部索引、保存済みoriginal-boundary/ACS option/frame/env観測の数値。ACSや外部一次資料を新規照合せず、内部の責務・状態・予算に対する反例を点検した。製品・状態・承認の変更は行っていない。

## 指摘

### 1. [should] record途中で交渉を解除した場合のEORが、保持中recordを閉じるか未定義

根拠: `design.md:80–82`、`decisions.md` D2、`research.md` F3。解除でmodeが戻ること自体は既存ACS観測に根拠がある。一方、designは「recordはEORまで保持」「未交渉EORではRecordを発生させない」を同時に述べ、解除前に溜めたrecordの終端policyが定まらない。

反例: 両方向BINARYを成立→通常byte Aを受けrecordに保持→WONT BINARYで不成立→B/IAC EOR→再合意→C/IAC EOR。Aを解除後EORで閉じる、破棄/エラーにする、継続して後のCとACにする、のいずれかでevent順序・内容が変わる。単純に現在modeだけでEORを分岐すると、NVT Bを先に返し、Aが後のrecordへ混ざる可能性がある。「原版からの差」一般ではこの選択を確定できない。

代替案: **recordを開始した時点の所属と現在modeを分け、解除後最初のEORで保留recordをどう確定するかを一つに固定する**。ACSで確定できる部分はrootが確認し、情報保持/安全上別policyを取るなら独立目標へ明示する。上の系列と、解除時空record・解除中close・両protocolのうち片方だけ解除（もう片方は成立継続）を入力にし、全cut/byte分割で同じrecord所属と順序を検査する。ここでACSの正解を推測して書き込まない。

### 2. [should] owned設定に含むUserVar.rawの保持byte予算が無い

根拠: `design.md:34–42,55,67`。config予算はUTF16合計と変数件数、SB予算は保持中SB/認証待ちrequestとして定義される。`UserVar.raw:Option<Vec<u8>>` の総byteはどちらのconfig数値にも含まれない。

反例: name/valueが小さくrawだけ巨大なUserVarを複数渡すと、text 65536unit/件数4096を満たしつつengineに保持するrawは任意サイズとなる。後でその名前が要求されれば送信予算で拒否できるが、要求されない間の長期保持量は制限されない。caller自身がVecを用意する費用と、engineが所有し続ける設定量の契約は別である。現在の「clone/確保前検査」をrawにも適用するための数値が必要。

代替案: `max_config_raw_bytes` を追加するか、独立したconfig byte合計（UTF16はunit×2、rawはbyte）を定義する。既存max_config_text_unitsをrawにも使うならfield名と単位を明記して変える。constructorで**全変数の合計をchecked計算**して受理前に検査し、上限ちょうど/1超過・各rawは小さいが総和超過・非要求変数・valueとraw両方（raw優先でも両方保持する量）を試験する。既にcaller-ownedで渡されたVecの初期確保をlibraryが防げるとは主張しない。

## 反証を試みたが追加指摘にしなかった点

- owned event batchが先に生成される点は、close/send failure後に残batchを捨てるcaller契約とexampleでの実演まで規定されている (`design.md:85`)。その制約を後続adapterにも引き継ぐ限り、callbackをpure engineへ戻す必要はない。
- tokenはengineごとのArc identityとgenerationを両方使い、別engine/staleで現待機を変えない (`design.md:75`)。世代番号だけで接続を識別する設計ではない。
- 認証失敗/seed無しはFailed+caller seedで扱い、plaintext fallback無し、cancelはFailedまたはcloseという明示入力になっている (`design.md:77,100`)。認証形式検証をwireへ重複させる必要はない。
- raw UTF16とLegacyCleartextを通常ACSのUnicode認証成功として扱わず、case変換全域のruntime一致も主張していない (`design.md:26,69`、D4)。不確定な非ASCII認証を実hostで試すscopeを追加しない。
- option方向・重複/解除、SB途中optionとIAC継続、GA/未知commandの情報保持例外は、原版goldenとは独立した目標にする設計である。保存frameのSB-AO経路には通常dataとして00が流れる例もあり、単なるSB継続ケースへ一括正規化しないことが実装上重要だが、既存の全frame/cut比較方針で検出できる (`acs-frame-observations.json` id `sb-iac-245`)。
- 原版oracleが意図した差の正解を作る設計ではなく、original_replay/intentional_correction/js_observationとACS/資源の独立目標が分離されている (`design.md:88–92`)。serializer失敗を原版の拒否へ分類しない条件も明示されている。

設計修正後は上記2指摘の解消と追記範囲だけを再点検すればよい。外部事実の採否/追加実測はrootが判断する。

## Round 2: D6修正範囲の再点検

CHECK: ok
FINDINGS: 0

前roundの記録は当時のsnapshotとして保持する。今回の判定は修正後design/D6と保存された数値に対するもので、ACS一次資料の再照合はしていない。

- 指摘1は解消。`design.md:83` が実際のmode下降時だけbuffer全体を検査し、完全GDS列なら順序を保ってcontrol返信前にRecord化、途中header/payload/不正ならcall全体をProtocolError/Closedとする。もう一方のprotocol成立時、空buffer、再合意後の所属も明示され、旧byteが後のrecordへ混ざる未定義分岐は無くなった。`design.md:93` の複数GDS/途中/全cut試験と、`:101` のcomplete再生を含むfatal分類により、検証可能な仕様になっている。
- `acs-mode-boundary-observations.json` は独立JVM2回一致、prefix 0/5/10byteに対してdisplayed_b=1/0/1、exception=nullを保存する。これは完全/途中の差を示す証拠であり、「ACSも途中でProtocolErrorにする」という証拠ではない。D6は途中の無通知損失に対するRustの明示拒否を別判断として記しているため、保存数値から正解を捏造していない。複数完全GDS等の一般化は設計上の情報保持policyとして独立試験する範囲である。
- 指摘2は解消。`design.md:40,45` がraw総byteを独立1MiB予算で定義し、constructor受理前に全変数を数える。raw優先でもvalueの保持量を除外せず、非要求変数も含め、caller初期確保とは区別する。`:93` の総和超過/非要求/value併存/ちょうど・1超過は指摘の反例に対応する。
- 追記D7はENV完全名/seed8byte一括skipを情報保持例外として明示し、原版観測とACS観測を別保存する方針を維持している。今回の2指摘修正を打ち消す変更や、新たなmust/shouldは見つからなかった。

本ファイルのみ追記して凍結。状態・承認・製品は変更していない。
