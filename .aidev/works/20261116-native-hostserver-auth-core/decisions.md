# 決定記録

## D1: ホスト認証pure coreを独立full×autonomousで実装する

- 背景: 上位native-hostserverのT1を0989df0で点検/検証/commitしcleanを確認した。T2/H0はclient/serviceと独立に検証・着地でき、DES/admission/返答等の詳細調査が必要
- 決定: 新規nativeのpure codec/認証計算/秘密ownerを本workが所有し、requirements/research/design/必要architecture/tasks/coding/test/review/deliverを自律実施する。base/EBCDICのみを前提workとする
- 理由・代替案: 上位全体workのdeliverを前提にして循環させず、詳細researchを省くsubtaskにも落とさない。旧Node互換/移行処理を作らない。actual I/O/TLS/host認証は後続client ownerへ渡す
- 影響: 上位T2は本workの実装/検証/deliver前に完了にしない。taskごとの点検/strict/local commit後に次へ進み、最後までpushしない。WindowsGUI保留をpure workの前提にしない

## D2: Sourceの情報損失・暗黙補完をnative契約へ持ち込まない

- 背景: research F3/F5/F6で正規化後userの10byte切捨て、属性の固定offset誤読/欠落password-levelの0補完、全trim配列例外を観測した
- 決定: userは元/正規化後のUTF16長を検査して10を超えたら拒否し、切捨てない。属性はchecked LL-CPで読み、singleton重複を拒否、欠落password-levelはOptionで保持し計算へ黙ってDESを渡さない。全trimのSHA入力は固定エラーへする。国別aliasはSource同様wireと正規化文字列を分け、SHA1のcanonical reverseとlevel4の元の正規化文字列を混同しない
- 理由・代替案: Sourceの不正値/情報損失まで模倣すると別ユーザーへ送信したり誤った方式を選ぶ。合成2反復/独立計算が根拠であり、実機が並替え/重複を送るとは主張しない
- 影響: 対応正常値の計算/通常要求は原典へ合わせ、異常/曖昧な入力はnativeエラーへする。上位の過去のF10は当時のSource観測のまま残し、native採否をこの決定へ紐付ける

## D3: protocol用cryptoと自前secret ownerを使用し、消去の限界も明示する

- 背景: DES/SHA1/2/PBKDF2の独立数値目標があり、依存のzeroize feature/Dropと一時bufferの限界をrootが現物で確認した
- 決定: des0.9.0/sha1 0.11.0/sha2 0.11.1/hmac0.13.0/pbkdf2 0.13.0/zeroize1.9.1を固定候補とし、必要zeroizeを有効にする。秘密ownerを手書きの固定Debug/DisplayとZeroizing storageで持つ。依存の一時値、コンパイラ/OS/callerの全copy消去までは保証しない
- 理由・代替案: 暗号primitiveを独自実装/Source逐語移植せず、確認済みRustCryptoを使用する。DES/SHA1はホストの当該password-level用であり、TLS/秘密永続化の方式選定ではない
- 影響: 通常ログ/serdeへの本文露出と自前bufferの消去を試験・型・依存根拠で検証し、解放済みメモリをunsafeに読む試験や全内部消去の偽の主張を作らない


## D4: probeの部分stdout保証を処理段階と最終I/Oに分ける

- 背景: design独立点検R1で、最終stdoutのI/O失敗まで部分出力無しと読むと保証できないというnit1件があった
- 決定: schema/処理/出力上限では途中結果を書かず、全体組立て後の最終I/O失敗はexit3と部分JSONの可能性を明記する。受信側はexit codeと完全JSONを両方確認する
- 理由・代替案: 単一JSONの組立てとOS書込の原子性は別であり、pipe failureまで出力transactionを保証しない
- 影響: 該当2箇所を最小修正。native encodeのResultで部分frameを返さない契約は維持する


## D5: Source数値ownerをcrate内test dataへ単一移動する

- 背景: 通常試験を.aidev/ACS/Nodeから独立させるため、architectureのfixture所有で7観測fileの単一移動を定めた
- 決定: T1で7fileをcrates/hostserver/tests/dataへ移し、全SHA256不変を検査した。観測metadataのfixtureをrepo相対へ明記、各researchとfixture-owners.mdから辿れるようにした
- 理由・代替案: 同じ期待数値のコピーを複数workへ残さず、production tableからexpectedを生成する同義反復にもならない。出典/計算条件は元workに保持する
- 影響: 開発用fixtureの配置だけを変更。旧ユーザーのデータ/設定/互換codeは作らない。base/ebcdicの既存APIを使わないpure段階に未使用Cargo依存を足さない（domain errorと認証固有文字規則はhostserver所有）


## D6: T1のsecret所有と回帰を実経路へ結線する

- 背景: 別context作者のT1をrootが確認し、encode中のVecと生成後ownerの境界、code table対照テストの役割を確認した
- 決定: encode中からZeroizingを使い成功時だけSecretBytesへ所有transferする。コード対照だけの22行テストを、秘密を含む実際の不正LL/過大frameから固定error/非露出/原因無しを確認する回帰へ置換した。通常testは8件で、Source59frameは1件の内部対象
- 理由・代替案: 自前中間bufferも所有/消去下へ置き、実装tableの同義反復を避ける。数値目標と意味破損7件で挙動を検証する
- 影響: Linux/Windowsとも8test/Node無し2binary/format/clippy成功、mutationは全件runtime捕捉/compile0/byte復元、独立T1点検0を確認。実認証や全内部copy消去は主張しない


## D7: cryptoのfeatureと入力所有の費用境界を明示する

- 背景: T2ではpinned APIの型/traitをrootが現物で再確認した。Password/Factorが所有Stringを受け取るため、不正な大容量入力の消去費用と固定KDFの費用を混同できない
- 決定: DES0.9はBlockCipherEncrypt/KeyInit、SHA0.11はDigest、PBKDF2 0.13はhmac featureのbytes関数を使う。HMAC direct dependencyはPBKDF2のtransitive版固定とzeroize feature明示のために置く。無関係な未使用path依存は足さない
- 理由・代替案: 確認済みの公開API/必要featureを使い、旧crate版の記憶で書かない。受理後の計算は128unit/10022roundで有限だが、既にcallerが確保した不正StringのDrop/消去はそのcapacityに比例する。O(1)や全copy消去を保証しない
- 影響: probe/実I/O callerは外部入力のbyte上限も持つ。T2は認証固有型/計算を実装し、実認証/接続/TLSへ成功を昇格しない


## D8: 観測765の固定合成seedをprovenanceへ補う

- 背景: T2作者が765行のfixtureにclient/server seed欄が無いと指摘した。rootが元の独自観測helper AuthenticationFactsの固定入力を再確認した
- 決定: 認証観測metadataへ合成client1..8/server8..1/sequence1と準備条件を明記した。要求観測metadataにも合成user/factor/認証byte列の条件を補い、時刻seedのzero-normalizeと区別した。numeric ownerの内容/hashは変更しない
- 理由・代替案: seedを記憶や出力から補完せず、再現可能な独立入力として持つ。これは合成値であり、実機seed/資格情報の保存ではない
- 影響: T2のアンカー不足による追加照会としてunplanned lookup1を記録。Source成功とnative357候補等の件数を混同せず、実装後に実際の経路で検証する


## D9: 長いKDF keyとtrimしない空白の独立目標を補う

- 背景: T2の128unit/補助scalar/trim境界は予定範囲だが、旧765のpasswordは短く、HMAC blockより長いUTF8 keyやTAB/NBSP等が独立目標に無かった
- 決定: rootが同じ既知原典helperへpublic password setterも通す600合成caseを2JVMで観測し、全正常224を独立Pythonで照合した。ASCII128/129unit、補助scalar128/130unit、TAB/LF/CR/NBSP/各space、digit DES9/10、alias/正規化後超過等を含む。Source numeric/hashと条件を単一ownerへ追加した
- 理由・代替案: 短いkeyの一致から長いkeyや広いtrimを推測せず、予定の境界を原典/独立計算の目標で検証する。private helperだけの上限緩和をpublic admissionと混同しない
- 影響: native正常168は採否からの候補で、実装試験で実数を確認する。rootは追加の実機操作/原典表現の転用をしない。既存7fixture/hashは不変

## D10: T2の境界回帰と変異の対象経路を補正する

- 背景: rootの意味破損試験で、正規化後の上限を11へ緩める変異は当初の12unit超過例だけでは捕捉されなかった。またKDF回数の変異に対してsalt/helperとreference primitiveだけを見る私有testを選ぶと、productionのlevel4経路を通らなかった
- 決定: 公開UserIdの負例へ正規化後ちょうど11unitになる合成入力を追加し、回数/encodingの変異は既存の公開password_substitute数値matrixへ当てる。12種すべての最終runでruntime failure/compile rejection0とsource byte復元を確認した
- 理由・代替案: 観測した未捕捉を隠さず、欠けた境界と検証器の対象選択を分けて補正する。固定roundを私有test内の同じ呼出しで対照するだけでは本体の退行を捉えない
- 影響: public integration8/private4/既存wire8という通常test数は不変。Windowsのas_chunks lintも修正し、最終の両OS検証を改めて実施する。D8/D9の候補件数は通常経路で765行が357一致/170user拒否/210password拒否/28全trim拒否、600行が168一致/300user拒否/30長さ拒否/102DES拒否となることを確認した。実host認証は未検証

## D11: T3のfactor中間を固定bufferに置きwire費用検査を一元化する

- 背景: rootはT3着手時に実ACSの要求5classを再直読し、Source53frameのheader/LL-CPもscratchで独立に走査した。追加factorを含む要求のheap中間や独立のLL/preflightを増やす必要はない
- 決定: typed Service6/CloseService4だけを受理し、factorはAdditionalFactorの4096UTF8 byte上限とCCSID4byteを含む固定4100byteのZeroizing中間へ置く。最大5個の借用parameterを既存encode_frameへ渡して全長/個数/LLの費用検査とoutput確保を一元化する
- 理由・代替案: SecretBytesを一度作ってから再encodeする方式や、別のvalidatorで費用規則を複製する方式を避ける。sign-on level<18、一般serviceのsupport未確認/falseではfactorを省略せずUnsupportedFactorへする。seedはcaller明示値で、Source fixtureの時刻seed zero-normalizeを製品の変換へ持ち込まない
- 影響: Source53入力のうちwire45一致、HOSTCNN2/省略factor6はnative拒否となることを通常試験で確認した。10種の意味破損は全件runtime failure/compile rejection0、source byte復元を確認。rootがmodule登録/format/Cargo/各OSを所有し、socket/実認証/GUIの成功は主張しない

## D12: T4診断の正常layoutをSource単体/一覧と独立経路で照合する

- 背景: T4では7個のlength付きfieldとcount/order/raw保持を実装する。rootは実ACSのreply4classとparseMessage/parseMessagesを再直読し、既存F7のbyte事実を起点にした
- 決定: 合成CCSID1208/37の各2messageをfresh JVM2回で取得し、Source単体/一覧4件の一致、独立Pythonのlayout/metadata/全rawfieldと復号4件の一致を確認した。数値はacs-diagnostics.jsonを単一ownerにし、条件/hashをsource-observations.jsonへ記録する
- 理由・代替案: Source表現を写さず、raw/encoding/field順序を独立の数値目標で検証する。Source file/libraryのtrim済み文字列は観測事実として残し、nativeは元のraw paddingも保持する。CCSID1208の補助scalar、置換データ内NUL、count前後とunknown CPを含む
- 影響: Source helperはscratchのみ、fixtureのparameter_regionは完全なreply frameではないと明示する。通常回帰は各regionを正しいnative検証用header/templateへ包み、4messageのrawを照合する。実機の診断/認証成功やnative testの成功件数へ自動配賦しない

## D13: T4の秘密非表示回帰を数値表現の漏えいにも届かせる

- 背景: rootが診断Debugをraw text bytesの数値列へ変えると、当初の文字sentinelだけの試験は成功してしまうことをruntimeで確認した。文字列断片が無いことだけでは、同じ秘密の数値表現を除外できない
- 決定: reply/encoded identifier/raw date/diagnostic/unknown iteratorのDebug/Displayを許可された固定表示と完全一致で検証し、診断iteratorとgeneric Parameterは許可された件数/CP/長さmetadataのみを照合する。残り3replyのDisplayも確認する
- 理由・代替案: sentinelを数個追加するだけにせず、許可する出力の範囲を固定する。通常case数は11のままで、診断/identifierの数値Debug変異もruntime failureになることを確認した
- 影響: T4の16意味破損は全件runtime捕捉/compile rejection0/source bytes復元。rootは2箇所のclone lintをfrom_refへ、~~日付のコメントを7成分ではなく7byteへ修正し~~（exact7の解釈は20261116-native-hostserver-client F12/D35で撤回）、再借用のexpectがimmutable ownerの検証済み不変条件であることも明文化した。Source/secretの完全消去や実認証/実GUIを保証する主張は加えない

## D14: T5の秘密配列はschema visitorから直接消去可能ownerへ読む

- 背景: 既存内部display probeの汎用Strict Valueとwire probeのchild harnessをrootが直読した。本probeは資格情報を扱うので、汎用JSON Valueへいったん蓄積してから機密配列を複製する必要はない
- 決定: serdeのschema専用visitorでduplicate/unknown/必須field/型を閉じ、byte/UTF16/seed/expected配列は初めからZeroizing storageで所有する。必要な成長はcheckedな幾何拡張とし、旧secret allocationを消去してからDropする。全schema/操作数/KDF回数の検査後にpure APIを呼ぶ
- 理由・代替案: 自前機密bufferの通常reallocationによる残留と固定刻みの二乗copyを避ける。UTF16文字列化もchecked2passと予約済みZeroizing Stringを使い、frame/passwordへ所有transferする。serde内部/キー/コンパイラ/OS/stack/callerの全copy消去までは保証しない
- 影響: serde/JSONはverification用dev依存だけに置く。rootはLinux/Windowsの同target-dirでexamples事前build後にchild試験を行い、schemaの拒否とnative API拒否/不一致、local I/Oを設計のexit codeで区別する。通常testと実認証/GUIを混同しない

## D15: T5のexit分類と出力上限を実経路・独立仕様値で検証する

- 背景: 初回50testは成功したが、rootがI/O失敗のexit3を2へ変えるとhelperだけの私有試験は成功した。出力上限を65537へ変えても、同じ実装定数から境界を作る試験は成功した
- 決定: 標準I/Oと注入streamの両方が使うprivate exchangeを切り出し、read/write/final flush/部分write失敗を実exit3・固定stderr・不完全JSONの無効化まで確認する。出力のCount/serialize exact/+1は独立した仕様値65536byteから作る
- 理由・代替案: helperのErrとprocess分類、実装上限と仕様上限は別である。単なるassert定数対照にせず、実際のwriter/serializationを通す。追加の私有public APIや本体への互換処理は作らない
- 影響: rootの17意味破損を全件runtime failure/compile rejection0で捕捉し、Source bytes復元とbare example再buildを確認した。blackbox変異は毎回実行adapterを事前buildし、stale binaryでの見かけの捕捉を避けた。serdeはworkspace定義に無かったため既存tn5250と同じdev-only 1.0宣言へ直し、growthのmanual_clamp lintも修正。全copy消去/実認証/GUIの主張は増やさない

## D16: T6は全workspaceの統合結果とpure/実機境界を公開手順へ引き渡す

- 背景: T1–T5をtaskごとにcommit/clean確認した。H0以外の基盤とdev依存の結線も確認し、利用側がexamples事前buildやpure成功の範囲を取り違えない手順が必要
- 決定: 全workspace fmt/build、SCS/TN5250/hostserver examples、clippy警告拒否、all-targets testを両OSで直列実行した。Linux474/Windows473（各49binary）、失敗/ignored0。同binaryのNode無し再実行も同じ件数。Linux専用Xvfb上のsmoke2command（HTTP/Tauri5scenario、SCS4case85step）も成功した
- 理由・代替案: package50/fixture行数/Source経路重複/Node無し再実行を通常test件数へ重複加算しない。新probeはverification専用exampleで、実起動を行うblackbox8caseへ集約し、製品起動smokeCommandsは既存HTTP/Tauri/SCSを維持する。後続test-resultへその理由を引き継ぐ
- 影響: 新referenceとWindows/AGENTSに実API・消去/費用の限界・pinned依存の根拠・exit/完全JSON契約と再現例を記す。rootは固定版manifestのlicense/MSRVを現物でも確認した。Windows GUIの別workはScreen-saver/error5により未完了のまま保持し、Rust実認証/接続/TLS/macの成功へ広げない。T6後の正式test/review/deliverを省かない

## D17: Node無しのpackage fresh buildを空targetで追加確認する

- 背景: AC6のbuild/test/probeをNode無しで使える根拠を、compiled testの再実行だけに依存させない。全workspace buildのcache再利用と、packageを空targetへbuildする条件を区別する
- 決定: LinuxはRust/linker等だけの明示tool PATH、WindowsはRust/MSVC/system toolsだけのPATHでnode/npm未解決を確認し、両OSとも空の別targetでhostserver package/examplesをoffline/locked buildしてexit0を得た
- 理由・代替案: システムのNodeを削除せず、作業固有の子環境で依存の有無を検証する。Windows初回は検証wrapperのPowerShell StopがCargoの進捗stderrを例外扱いしたため、その条件を修正し、Cargo残留0と新たな空targetを確認して取り直した。これは製品のcompile失敗ではない
- 影響: package fresh buildの条件をintegration receiptへ追加し、全workspaceのcold buildや実認証の成功へ広げない。cross R1は0件で、追加検証後もRust source/製品assetsは変更していない

## D18: task別履歴を保ったlocal deliverとして上位T2を同期する

- 背景: 6taskをaidev内で検証/独立点検/strict/local commitしてきた。formal test/reviewも通過したが、remoteと既定branchは無く、local branchは既存feature/native-server-foundationのみ。trackerはnone、backlog directory/刻印も無い
- 決定: userの中間push禁止/全task継続を優先し、H0のdeliver記録と上位T2完了だけを追加local commitする。PR/pushや既定branchへの既着地比較は利用可能な対象が無いので実施しない。次は上位T3の独立full workへ進む
- 理由・代替案: 6taskはゲート外の既着地ではなく、このworkのcoding内で依頼どおりcommitした履歴である。規模は開始点0989df0からのH0実装/公開文書差分（.aidev除外）36file/6571insert/9deleteで一度計上し、record-only staged差分を0として実装規模を消さない
- 影響: 上位統合workは後続にこの実装規模を重複計上しない。Windows入力GUI/親移行全体は未完了のまま。実接続/認証/TLS/業務操作の未確認をnative-hostserver-client以降へ渡し、後から必要になるremote情報の確認を今の独立作業の停止条件にしない
