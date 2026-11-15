# 決定記録

## D1: 新native画面境界をfull autonomousで設計する
- 背景: native-fresh-installをe5f986dでdeliverし、親T10の画面modelは未実装。ユーザーの新規利用者/Node排除/確認必要まで継続の指示がある
- 決定: 旧screen workを再開せず、画面・欄・参照/入力検証のnative境界を新workで確定する。共有protocol/public型と秘密境界に触れるためfullとし、autonomousを継続する
- 理由 / 代替案: 旧20型117memberの再現は新規製品の価値にならない。完全命令適用/Sessionを一度に実装せず、後続が使える意味と安全を先に確定する。ACS原典はrootが再読する
- 影響: requirements→research→design対抗点検→architecture必要判定→tasksを経て、taskごとlocal commitする。中間push/remote作成無し、個別work完了で停止しない。前提依存はCLIに記録済み

## D2: 意味文字・物理桁・rawを型で分け、公開面は秘匿済みだけにする
- 背景: ACSはhost/text/DBCS/attribute面と表示長/返却byteを分ける。既存Rustにscreen consumerは無く旧snapshotの型を維持する必要はない
- 決定: 0起点のchecked geometryとtyped cell/fieldからowned Screenを構築し、private rawを保持する。public snapshot/text/searchはhiddenを先にmaskしてrawを出さない。欄は定義順を保持し、ACSのfield lookup/FFT参照と完全Tab dispatcherを区別する
- 理由 / 代替案: Stringへsentinelや継続桁を埋める旧表現を避け、DBCS physical幅をUnicode幅から推測しない。秘密をString化してから消す案ではなく、走査時に公開可否を判定する。完全編集/命令適用は別workだが、そのためのrawを捨てない
- 影響: 新screen専用limits/error/型を作り、WireLimitsを画面の費用へ拡張しない。新規API以外のadapter/旧JSON受付や観測用全member反射は作らない

## D3: 静的な文字規則と完全editingを分ける
- 背景: F9/F10の実測でsignedとnumeric-onlyは異なり、bypass/IO、DBCS either切替/mandatory/monocase等は別の状態を使う
- 決定: 本sliceは明示した入力位置・文字・encoding形の静的規則/表現可能性を検査する。文字のtrim/host-current免除/暗黙uppercaseは行わない。mode切替/挿入・フィールド消去/鍵盤lockなど完全editingの成功は返さない
- 理由 / 代替案: 旧validateFieldContentのString wrapperを新APIへ改名してもACSのkeyboard規則にはならない。新native規則を明示して後続のediting前後に適切な段階で利用する
- 影響: signedの符号桁policyとDBCS/Unicode encoding形を明示引数へし、未確認の全keypressや貼付を合格へ混ぜない。検算はtrim無しのhost byteの下位nibbleとして別関数にする

## D4: 対抗点検でglyph-span秘匿とUnicode/DBCS複合条件を補強する
- 背景: design round1でshould2。Twoの片側だけがhiddenだとlead文字が漏れ、Unicode欄のOnly/PureがUnicode form整合とDbcs必須の両方を要求して矛盾していた
- 決定: 両桁の秘匿をORし、全公開経路で同じspan-aware walkerを使う。非UnicodeとUnicodeのform許容を別に明文化し、Unicode Only/PureはUnicode formのTwoを要求する。静的幅とwire encodingは独立に扱う
- 理由 / 代替案: 安全のためにrawを失わせず、公開文字を作る前にglyph全体をmaskする。ACSのUnicode欄とDBCS種別を構造都合で一律禁止せず、型の組合せを正しく表す
- 影響: model/公開text/searchの共通guardと境界試験を必須にする。rootもControlの有効集合と07のDEL表示を既存constants実体から補足した。実装に進む前にdesign第二roundを点検する

## D5: 実ACSの長さ規則を再測定し、自己検算の一律33制限を破棄する
- 背景: T2のroot再測定で270組合せを別JVM2回検査し、Only/Pure/EitherのDBCS長さ条件がself-check上限より優先される事実を確認。Only+M10の34桁はcheckFieldLength/checkFieldValidityともtrueだった。以前F12/designの一律33以下は原典の条件順を読み落としていた
- 決定: self-check33上限はNone/Openだけへ修正し、DBCS3種は各最低/偶数長を優先する。後続self_check_hostは非空byte列をRawBytes/Work予算内で検算し、一律33制限を持たない。Unicode返却byte上限は実2octetを表すOption<u16>にする
- 理由 / 代替案: 過去の設計より原典/実測が上位。長いDBCS自己検算を構造都合で拒否しない。Field/Screenの表示範囲・予算は別に維持し、検算の総和は法内で累積してoverflowを避ける
- 影響: research/design/T2実装と直接目標を同期。旧blanket33変異を検出。design独立点検は上限2round実施済みのため3roundを作らず、変更規則はT2独立taskcheckと最終reviewへ渡す。数値証拠はmeasurement-evidenceのFieldMetadataFacts。FFW全65536の11flagも二runで追加確認した

## D6: 実際の全走査をWorkへ計上し、Control診断も値を伏せる
- 背景: T3ではfield検証/progress/hidden適用の3走査があり、cacheの初期化/closureとTwo書込も確保前に予算を予約する必要がある。Control inputはScreen構築前には任意u8を保持し得る
- 決定: constructor Workを3n+3f+hidden範囲長合計+2Two、snapshotは2n+fとして前払い検査する。private/public ControlのDebugはbyteを出さず分類だけにする
- 理由 / 代替案: allocation後にWork不足を知る経路を作らず、callback/外部counterを使わない。非表示前の構築inputの診断も本文/raw伏せという同じ規則で扱う
- 影響: T3直接試験/変異/独立点検と両OS87試験で確認。T4もこのwalkerとcall-local予算を再利用し、別の秘匿判定を足さない

## D7: FCW8800の存在状態をnative enumで保持する
- 背景: T4のFFT再読/追加二JVM観測で、FCW8800はtarget=0でもisCursorProgressField=trueかつcursorProgressOnを有効にする。continued中間/末尾の逆進で標準listに無い現在欄を0番とみなし、target0の欄へ戻る結果が変わる。順方向のfallbackだけからzeroを未指定と判断していたT2/T3設計は不十分だった
- 決定: progressはOption<usize>からProgression::{None,Sequential,To(usize)}へ変更する。Sequentialが明示FCW8800、Noneが未指定、To(0)は不正。reverse照会ではenabled状態とraw target0（None/Sequentialの両方）の意味を分ける。T4内でproducer/consumer/既存native試験を同時同期する
- 理由 / 代替案: 実protocolの存在bitと値を別に保持するnative enumであり、旧JSのundefined/null互換ではない。新事実を過去決定より優先する。完全PS BacktabはSO直前再調整/例外が別にあるため、pure FFT用目標も別経路で二run取得した
- 影響: ZeroProgressFactsのascendingでcursor49/69はdisabled29対enabled9、reverseでdisabled9対enabled89。ShiftFftFactsは全4種1920位置で再現、PSとの差8位置を混ぜない。designのdoccheck上限2を越えて追加roundを作らず、T4独立taskcheckと最終reviewへ変更規則全体を渡す

## D8: 進行機能のglobal状態を欄の存在から導出しない
- 背景: T4追加原典確認でcursorProgressOnは独立のFFT状態と分かった。rootはflagをreflection設定せず、実addFieldToFFT(8800)→clearFFT→通常/continued4欄を追加した。別JVM2回でclear後もflag=true、進行欄は0、cursor109のprevious=9を確認。欄から導出したfalseなら29になり、D7のpresenceだけでは不十分だった
- 決定: D7の「欄の任意Progressionからglobal enabledを導出する」案を撤回する。ScreenへNavigationState{cursor_progress:bool}を独立して渡し保持する。newの引数を直接更新し、旧signature wrapper/自動補完は残さない。public snapshotにも安全なmetadataとして同状態をコピーする
- 理由 / 代替案: ACSが独立した状態を持つならnative側もその構造を持つ。Field Progressionはper-field存在/targetとして引き続き必要で、globalflagとは別責務。clear処理自体は後続datastreamで実装する
- 影響: T4でfield/model/既存試験/参照をpaired更新。ClearProgressFactsの数値とZeroProgressのenabled true/false全20ケースをnormal目標に含める。完全host/PS dispatcherの挙動と合成FFT stateの観測を混同しない。独立T4 taskcheckと最終reviewへ渡す

## D9: 静的文字検査と欄全体の返却byte制約を分ける
- 背景: T5は1scalarの文字種/form/encoding/physical幅を検査するが、欄全体の現在本文やREAD生成を受け取らない
- 決定: UnicodeField.max_return_bytesはmetadataとして維持し、今回の静的validatorでは総返却量も1scalar単独の最大返却量も判定しない。欄全体の生成時の検査は後続完全editing/READへ残す
- 理由 / 代替案: 1scalar符号化長と欄全体返却の実機挙動を同一視する追加規則は未確認。field-wide上限を失わせず、現在の合格範囲を拡張しない
- 影響: designの静的範囲とT6引継ぎに明記。旧形式の互換入口を作る判断ではない

## D10: native screenをlocal deliverし、命令処理へ継続する
- 背景: 6taskを別々にlocal commitし、両OS全体159/158、compiled32本ずつ、native回帰、生smoke、独立最終reviewを完了した
- 決定: 作業branchへ工程記録と台帳をlocal commitする。ユーザーの継続指示を優先してwork境界で止まらず、次のnative datastreamのrequirements/researchへ進む。途中push/PRを行わない
- 理由 / 代替案: remote無し、branchはfeature/native-server-foundationのみ。比較可能なdefault branchが無いためdefaultへの既着地比較は取得不能として省く。tracker:none/backlog無し。同workの段階task commitであり別workの既着地を再計上する事後モードではないため、開始e5f986dから全task commit累積で製品規模を測る（.aidev除外）
- 影響: 親T10-2のみ完了、T10全体は未完了。人間PRレビュー未実施。native GUIの合格を新端末入力/印刷等へ広げず、未確認をhandoffに保持。現在ユーザー判断を要する事案無し

## D11: 後続の実受信観測によりF13のhost表示由来の主張を撤回する
- 背景/証拠: 20261115-native-display-datastream D2/F7/F8で、旧HACL count>0待機がGDS0/local1欄でも成立することと、実受信後のFFT2/HACL57を確認した
- 決定: 当workのfield1は当時の初期buffer数値として残し、host初期画面到達の証拠には使わない。research/evidence/test-result/公開手順を同期する
- 影響: Cargo159/158、合成ACS数値/native実装、static scopeは変更無し。限定した新しい実受信観測は後続workが所有し、当workへ後付けの実機合格を計上しない
