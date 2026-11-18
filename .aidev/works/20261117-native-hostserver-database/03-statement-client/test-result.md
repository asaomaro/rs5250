# 検証記録: statement client

前半は各実装タスクの検証履歴です。末尾に最終ソースの正式testと、親の統合検証に引き継ぐ項目を記します。

## T1: 検証済み返信の明示共有

同じ最終source snapshotで以下が両OSとも成功。Windowsはnative MSVCのWindows成果物で、WSL側binaryではない。通常試験は合成入力/owned loopbackだけでJava/ACS/Node/実ホストを必要としない。

|検証|Linux|Windows native|
|---|---:|---:|
|hostserver default all-targets|538 / 60 binaries|538 / 60 binaries|
|hostserver client all-targets|688 / 62 binaries|688 / 62 binaries|
|hostserver pure docs|49|49|
|compiled client all-targets Node無し|688 / 62 binaries|688 / 62 binaries|

各行ともfailed0/ignored0。client examples build、hostserver client/all-targets Clippy（warnings拒否）、repository fmt checkも成功。失敗の無い初回Linux行列はdefault537/client687/doc49で、その後R1の試験oracleを補強したため最終行列を再実行した。初稿試験成功を最終の退行検出証拠へ読み替えていない。

receipt: `verification/t1-linux.json` / `t1-windows.json`。Node無しはLinuxの空PATH、WindowsのSystem32のみPATHでnode/npm/npx不在を確認してビルド済みtest binaryを直接実行した。ビルド時のCargo/Rust依存と、実行時のNode不在を区別する。

plain/RLEの独立合成返信で診断/属性/metadata/row/LOBの5consumerを同時保持し、physical/logical pointer同一性、元owner破棄後の読取り、最後のowner破棄でledger基準値への復帰を確認。private unitは共有indexのpointerとcontrol/index実capacity課金も直接確認する。共有のtiny work budget、元ledgerの保持上限、余剰physical/expanded/index capacityへの狭いcurrent capを独立に反証した。

## T1: root専管の意味変異

`verification/t1-mutations.json`の11件は1件ずつ適用し、関連試験のruntime assertion failureを確認してから元のsource bytesへ完全復元した。compile failureや単なる非zero終了を検出成功へ数えていない。

- physical/expanded backing capacityをlogical lengthへ、index capacityをcountへ変更
- 共有時current cap検査を省略
- 共有時work、共有handle payload、初回handle payload、shared control、shared indexの各課金を省略
- 共有時にrawを再parse/RLE再展開
- shared storageの余分なArcを解放せず保持

R1 should2はexpanded/index容量のoracleと初回handle課金oracleを補強して解消し、R2指摘0。全変異の復元後に前記最終行列を実行した。

### T1実施時点の未検証項目

T1実施時点ではT6〜T8が未実装。execute/fetch/next_result/cleanupの結線、Database open/属性を含むnative SQL実機、LOB remote能力/stream、transaction/取消、SQL probe/harnessはこの結果の範囲外。Windows GUIは入力desktopがscreen_saverであり保留。Linux/Windowsのcompiled試験成功をGUI/native input成功へしない。mac実機なし、TLS実ホスト/IME/clipboard/実印刷/長時間も未確認。既存program/親の保留を完了へしない。

## T2: 接続identity・消費handoff・options・絶対期限

最終snapshotのLinuxとnative Windows MSVCで、以下が成功した。各行failed0/ignored0。

|検証|Linux|Windows native|
|---|---:|---:|
|hostserver default all-targets|538 / 60 binaries|538 / 60 binaries|
|hostserver client all-targets|696 / 62 binaries|696 / 62 binaries|
|hostserver pure docs|49|49|
|hostserver client-feature docs|54|54|
|compiled client all-targets Node無し|696 / 62 binaries|696 / 62 binaries|

client examples build、hostserver client/all-targets Clippy（warnings拒否）、全stage完了後のrepository fmt checkも成功。client-feature docsを明示実行し、defaultで除外される新公開入口のprivate/非Clone契約も検証した。独立点検はR1 should1を修正し、R2指摘0。receiptは`verification/t2-linux.json` / `t2-windows.json`。

通常回帰では、actual bootstrapをowned loopbackで2回認証させ、同じprepare由来のidentity伝達・別prepareとの不一致を確認した。これは実ホスト認証ではない。private handoffは誤service全5種/要求又は実効cap<40でpeer EOFを確認し、正しい移譲ではmetadata/version/非既定peer・close期限/correlation/capをそのまま保持する。optionsは37/1208・未知codec・exact40境界とtyped policyを検証し、Deadlineは非zero/最大1日と時間経過後の同一absolute expiryを確認した。新Phase/SQL socket操作は追加していない。

root専管の24意味変異は`verification/t2-mutations.json`。prepare identityのglobal化、bootstrap/handoffでのidentity新造、service/effective cap/要求capの破壊、peer/close/version/correlation固定、codec fallback/CCSID固定とtyped options破壊、Deadlineのzero/過大/再生成を1件ずつ適用し、runtime assertion failureを確認して完全復元した。R1のpeer/close既定値問題は固定peer/default closeの変異で実際に落ちることを確認した。復元後の最終行列が上表である。

RDB入力/属性設定/open、registry/token/prepare/execute/fetch/cleanup、native SQL live、LOB/transaction/取消は未実装又は後続scopeであり、この結果に含めない。Windows GUI保留・mac実機なし・親の未確認範囲も継続する。T4で一時dead_code expectを外し、RDBのownerと保持admissionを結線する。


## T3: 資源台帳・封印token・単一operation予算

最終snapshotのLinux/native Windows MSVCで以下が成功。各行failed0/ignored0。

|検証|Linux|Windows native|
|---|---:|---:|
|hostserver default all-targets|538 / 60 binaries|538 / 60 binaries|
|hostserver client all-targets|721 / 62 binaries|721 / 62 binaries|
|hostserver pure docs|49|49|
|hostserver client-feature docs|63|63|
|compiled client all-targets Node無し|721 / 62 binaries|721 / 62 binaries|

client examples build、hostserver client/all-targets Clippy（warnings拒否）、全stage完了後のrepository fmt checkも成功。receiptはverification/t3-linux.json / t3-windows.json。feature docsは3tokenのprivate構築/非Clone/非Serializeも検査する。

初稿unit96は成功したが一時expect warningsがあり、Clippyのunused placeholder/accessorをrootが修正した。その後R1はmust2（単一operationを合成できない借用境界/課金前の探索）で差し戻した。過去のD10を破棄し、Resources/Countersと封印RegistryOperationへ修正。修正初稿は103成功/1失敗（試験oracleが固定admission1を落とした）で、原文確認後に期待値を訂正し、unit104成功を確認。これら初稿結果は最終行列の合格数へ加えていない。

R2は指摘0。R2後にrootがtest oracleだけを強化し、固定6lease/Registry破棄後の3tokenとidentityのexact保持量、stale可変操作、ID候補/owner比較のliteral課金、同scopeで第2frame拒否を検査した。通常registry試験25件も成功。rootの32意味変異は全てruntime assertion failureを確認して完全復元し、復元後sourceで上表を再実行した（verification/t3-mutations.json）。compile failureや単なる非zeroは検出成功へ数えていない。

主な反証は、操作/frame/session予算のreset、slot/ID/parent探索の欠落/訪問後課金、読取/変更の世代とDatabase/operation owner照合、counterの復元/戻し先世代/actualcounter無し回収、metadataのledger/role、Unknown/削除ack/早期ID再利用、世代wrap/poison、保持量、unknown countの0補完/result counterである。失敗/途中終了でも同じcounterへ戻ること、fresh admission失敗が資源を公開しないことも通常回帰で確認した。

同じscopeで実StatementRequestのencode・frame admission・返信metadata parse・columns適用まで通り、単独段階は上限以下でも合算が上限を越えると拒否される。満杯Limit/重複Busyの反復もsession workを消費し、上限後は走査できない。これはpure/owned fixtureでSQL実機成功ではない。

公開Database::open/属性往復の全体予算、statement prepare/execute/fetch/cleanup結線はT4以降。private Registry constructorの単独initialization合格を公開open全体の予算へ補完しない。具体的API/初期構築の結線・counter返却・remote stateの申し送りはregistry-handoff.md。RDB/Phaseの対資産、LOB/transaction/取消、SQL probe/live、Windows GUI/親統合は引き続き未確認又は後続scope。


## T4: Database open・属性2往復・事前課金共通I/O

同じ最終snapshotのLinux/native Windows MSVCで以下が成功。各行failed0/ignored0。

|検証|Linux|Windows native|
|---|---:|---:|
|hostserver default all-targets|540 / 60 binaries|540 / 60 binaries|
|hostserver client all-targets|734 / 62 binaries|734 / 62 binaries|
|hostserver pure docs|49|49|
|hostserver client-feature docs|63|63|
|compiled client all-targets Node無し|734 / 62 binaries|734 / 62 binaries|

client examples build、client/all-targets Clippy（warnings拒否）、全stage完了後のrepository fmt checkも成功。対資産Python contractの合成child試験はLinux/native Windows Pythonとも21件成功。receiptはverification/t4-linux.json / t4-windows.jsonとt4-python.json。pure Source属性2freshはt4-source-attributes-pure.jsonと親research F61。

初回unit113と通常default540/client732は成功したがClippyがprecedence4/drop_non_drop2で失敗した。R1 should2の不足は後方negative full SQLCAとSQL固定headerのbody前admission回帰を追加し、lintを括弧/lexicalscopeへ修正。修正unit115成功、R2指摘0。初稿結果は最終matrixへ加算していない。

rootの18意味変異は全てruntime assertion failureで捕捉し、元source bytesへ完全復元した後に上表を実行した（verification/t4-mutations.json）。physical送受信frame課金、未知CP/短SQLCA、既知warning、server診断CCSID、final parser/oldVRM/SuperExtended gates、effective frame cap、2往復絶対期限、modern Boolean/RDB CCSID、remote cleanup未知、後方negative SQLCA、SQL reply ID/template/date政策が対象。compile failureや単なる非zeroを捕捉へ数えていない。

変異初回はRDB anchorが2箇所で実行前assert停止。修正後にrequested CCSIDへの置換がSQLCA無しの成功fixtureでは未捕捉となり、そのrunを合格に数えず復元した。既存R1追加のfull SQLCA fixtureへselectorを変更するとruntime failureで捕捉できた。新規検証を捏造せずD18に経緯を記録した。

通常回帰ではinitとset/retrieveの合算work−1、4physical frameを同一operationで数える上限、body無しの不正prefix、partial write/await中dropの実peer閉鎖、未知failureのClosed/cleanup Unknown、最終request deliveryと先行成功往復数の分離を確認した。server CCSID37とrequested1208を異なる値とし、attrs/診断をcopy無し共有ownerで保持する。RDBは明示canonical入力だけで既定を推測しない。explicit RLE reply policyは両要求へ事前encodeされる。

これは合成bytes/owned loopbackの単独範囲で、実ホストSQL成功ではない。public prepare/execute/fetch/cleanupはT5〜T8、LOB/tx/cancel/probe/liveと親統合は後続。Windows input desktopはreadonly再観測でscreen_saver、GUI合格は未確認のまま保持する。F59のremote Unknownを本pure試験で解消しない。申し送りはregistry-handoff.mdのT4更新。


## T5: named RPB・prepare・prepared metadataと診断の所有

同じ最終snapshotのLinux/native Windows MSVCで以下が成功。各行failed0/ignored0。

|検証|Linux|Windows native|
|---|---:|---:|
|hostserver default all-targets|540 / 60 binaries|540 / 60 binaries|
|hostserver client all-targets|756 / 62 binaries|756 / 62 binaries|
|hostserver pure docs|49|49|
|hostserver client-feature docs|63|63|
|compiled client all-targets Node無し|756 / 62 binaries|756 / 62 binaries|

client examples build、client/all-targets Clippy（warnings拒否）、全Windows stage完了後のrepository fmt checkも成功。receiptはverification/t5-linux.json / t5-windows.json / t5-mutations.json。pure Sourceの別2freshはt5-source-prepare-pure.json / t5-source-nodata-pure.jsonと親F62/F63。実機を使っていない。

初回precheckはD23修正のtuple残存によるE0308が2件で試験未実行。修正後133成功/1失敗はfixtureのResults1/ExecutionResults64 containmentで、製品policyを弱めず整合を修正し、prepare64markersの実workでopenより十分大きい操作を作った。unit134成功後R1はmust1/should1。未結合NotSent回収証明をD26で撤去し、取得済み診断のownerをadmission/finalization失敗時にFailureへ戻した。R2指摘0、修正unit136成功。Clippyの3件とその後の未使用field1件は最小修正し、rootのtest-only補強後unit137/Clippy成功。これら途中結果を最終matrixへ加算していない。

通常回帰は3kind×2text modeの独立literal、named RPB/prepareのCP順序とbitmap、server converterと生成ID7/9998、final VRMのauthとの逆方向2case、3metadata family×2要求family、NoData/valid0/column absence/supplemental保持、full/short/後方negative SQLCA、known positive warningの保持、unknown7ffe/row380e/重複/marker欠落、RLE実圧縮返信の同backingを検査した。1e00/自動1801/1802/1f00/SQL再送は送らない。

text移管はspare capacityを含む同allocation pointer・source/target ledger exact fee・same-domain満杯時の二重fee無し・current UTF8/host byteの別寸法・狭いactual capacity/保持限界と失敗時の両domain解放・exact workを確認した。送信前入力失敗の予約回収とReady/ID再利用、foreign/stale token借用拒否、RPB write途中/drop/同絶対期限、実pre-write相関exhaustionのNotSent/Closed/peerEOF/次prepare不可、Unknownの回収不能/ID保持を反証した。

診断付きtotal_prepare work−1はopen成功後にprepare最終admissionでLimit/Closedとなり、Full SQLCA12を保持する。新finalize_replyの決定的試験はCreate/Prepare両stageを実owned交換/診断installまで進め、同絶対期限を明示待機で過ぎさせ、Timeout/ReplyReceived/ClosedとRegistryからのtake、Databaseが存命中のpeerEOF、Database破棄後のFailure診断読取を確認する。正常な完全返信後にExchange.finishそのものを故障させる防御分岐は、この試験では直接発生させていない。

29意味変異は全てruntime assertion failureを確認して完全復元し、その後上表を実行した。text寸法/capacity/fee/work/二重fee/旧lease漏れ/copy、版gate、ID/名前/CCSID/markerbitmap、RLE、unknownCP/短SQLCA/後方negative/positive warning条件、重複marker、Reserved回収/Ready、admission診断/最終2stage診断復帰、Unknown非回収、累積workが対象。各失敗logのpanic箇所/理由も点検し、compile failureや無関係な非zeroを合格に数えていない。

Sourceの原典ではdescriptor変更は実Bindings後のcommonExecuteBeforeなので、T5はdescriptor Reservedのまま保持しT6へ残す。execute/fetch/複数結果/cleanup、LOB/transaction/取消/probe/native live/GUI/親統合は未完了。F59 remote Unknown、Windows screen_saver、mac実機なし等の既存未確認をこの合格で解消しない。申し送りはregistry-handoff.mdのT5更新。


## T9: 開始/runの単一操作予算と未送信予約の所有基盤

R2以後に製品の分岐は変えていない。Linux/native Windows MSVCで以下が成功し、各行failed0/ignored0。

|検証|Linux|Windows native|
|---|---:|---:|
|hostserver default all-targets|540 / 60 binaries|540 / 60 binaries|
|hostserver client all-targets|768 / 62 binaries|768 / 62 binaries|
|hostserver pure docs|49|49|
|hostserver client-feature docs|63|63|
|compiled client all-targets Node無し|768 / 62 binaries|768 / 62 binaries|

client examples build、client/all-targets Clippy（warnings拒否）、最終repository fmt checkも成功。Linux通常行列後にprivate関数2件の責務docだけを補い、その最終sourceでcompiled client再build/Node無し実行とWindows全stageを確認した。receiptはverification/t9-linux.json / t9-windows.json / t9-mutations.json。

初回client unit147件成功。Clippyのtest-only不要mut1/意図的forget3は、不要mut撤去と将来Drop writebackへの退行を捕捉する理由付きallowへ限定して修正し、Clippy成功。R1 should1はActive guardのplain Drop/panic unwindの直接回帰不足で、修正前report後に3remote状態×2破棄経路を追加した。root独自の保持fee境界補強も加えunit149/Clippy成功、R2指摘0。中間結果は上表へ加算しない。

通常回帰はsame actual counter/resident operation stateの複数短借用、initial cost1が一回だけであること、mem::forget前の即時work/frame更新、総量−1とframe capの拒否、wrong-sessionと初期cost失敗時の元counter/rows/results保持を確認した。control leaseの終了ではactual counterを返し、次leaseだけが新scopeになる。

Pending reservationは一回選んだvacant slot、bind前のchecked nextgenとcleanup定数fee/guard保持/token/resource admission、未送信dropで両slot同nextgen・旧世代失効・保持解放・session無返金を検査した。Activeのabandon/通常Drop/unwindはReserved/Unknown/Liveそれぞれで資源・世代・counter・usedを保持し、恒久poisonで再予約と通常reclaim authorityのcontrol leaseを拒否する。unexpected Unknown Pending、foreign Registry/session、counter世代不一致、generation exhaustion後の閉鎖、preflight/cleanup work不足、各retention owner fee−1で半bindしないことを検査した。

rootの22意味変異は初回のruntime assertion failureで全て検出し、元のsource bytesへ完全復元した。初期cost、operation/frame reset、各scopeの即時更新、frame fee、session affinity、actual counter置換/Drop紛失、再借用時scope再開、Active poison/ClosedRequired、Unknown回収、resource/counter世代、cleanup/guard work fee、guard retained byte fee、exhaustion poison、vacant世代再利用、Active plain Drop処理欠落が対象。各logの失敗理由まで確認し、compile failure/無関係な非zeroを捕捉に数えていない。復元後に上表を実行した。

T9はprivate producer基盤であり、公開start_execute/Pending/run、実socket abort/正常実行完了の結線、bindings/Execution/Partial/execute/fetch/next_result/cleanupはT6〜T8へ残る。cancel/LOB/transaction/probe/live/GUI/親統合は未完了。F59 remote UnknownとWindows screen_saver、mac実機無し等の未確認も継続する。

## T6: SQL実行と出力・初回結果

同じ最終ソースをLinuxとWindowsネイティブMSVCで検証した。両OSでclient exampleとClippyが成功し、リポジトリ整形検査も通過した。失敗・スキップ0件。

| 範囲 | 両OSの各件数 |
|---|---:|
| default全ターゲット | 541 / 60バイナリー |
| client全ターゲット | 780 / 62バイナリー |
| defaultドキュメント | 49 / 1バイナリー |
| clientドキュメント | 63 / 1バイナリー |
| Node.js無しPATHでのコンパイル済みclient試験 | 780 / 62バイナリー |

原典の合成要求は新規JVM2回で一致し、Query/Change/Callと別種のCALL初回openを確認した。SQLCAの空・完全形の順序も別の原典パーサー経路で確認した。通常試験ではvendorコード・Java・Node.js・実ホストを使用しない。

通常oracleは送信前のowner/個数/LOC検査、結果なしの再実行、descriptor/実行/初回結果の累積予算、絶対期限、作成済みcursorの列と属性、出力順・NULL・mapping error、空の先頭SQLCA、取得済み診断・部分スカラー、送信後の破棄と相手側EOFを検査した。出力LOCを後から見つけても操作能力を発行せず、保持済みのスカラーを返して会話を閉じる。Windows GUI、実機SQL、実機でのdescriptor明示ackは未確認。

要求のscroll/hold/bitmap、CALL初回openのbitmap/制御項目、申告結果数、後発LOC時の閉鎖、先に完了したSQLの状態、SQL拒否の扱いを一つずつ変えた。9件全てが対象テストの実行時失敗で検出され、元のソースへ復元後に通常行列を実行した。詳細はverification/t6の各receipt。

## T7: 行取得と複数結果

同じ最終ソースをLinuxとWindowsネイティブMSVCで検証した。両OSでclient exampleとClippyが成功し、リポジトリ整形検査も通過した。失敗・スキップ0件。

| 範囲 | 両OSの各件数 |
|---|---:|
| default全ターゲット | 543 / 60バイナリー |
| client全ターゲット | 793 / 62バイナリー |
| defaultドキュメント | 49 / 1バイナリー |
| clientドキュメント | 63 / 1バイナリー |
| Node.js無しPATHでのコンパイル済みclient試験 | 793 / 62バイナリー |

F66の原典合成試験は独立した2 JVMで行取得と次結果要求の両方と、DATAの不在・空・件数0の区別を確認した。通常試験でJava・vendorコード・Node.js・実ホストを使用しない。

通常テストは3種類の終端と最終DATA、全DATA blockの合計、NULL・mapping error・未対応値とLOC rawの保持、要求/累積の異なる行上限、保持済みバッチでの保持量上限、破棄後も累積行数を戻さないことを確認した。先行結果の明示解放を条件に次結果へ進み、申告分を取得済みなら無通信で実行を終え、再実行できる。テストでは先行結果の閉鎖を既存台帳操作で再現した。公開close_resultの応答検証とLOC操作能力は後続タスクで実装する。Windows GUIとnative実機SQLは未確認。

カーソル閉鎖、空DATA、要求/累積行上限、次結果の要求ビット、申告数到達時の終了を一つずつ変えた6件は、対象テストの実行時失敗で捕捉し、ソースを復元してから通常行列を実行した。詳細はverification/t7の各receipt。

## T8: 資源の明示解放と接続終了

同じ最終ソースをLinuxとWindowsネイティブMSVCで検証した。両OSでclient exampleとClippyが成功し、リポジトリ整形検査も通過した。失敗・スキップ0件。

| 範囲 | 両OSの各件数 |
|---|---:|
| default全ターゲット | 544 / 60バイナリー |
| client全ターゲット | 804 / 62バイナリー |
| defaultドキュメント | 49 / 1バイナリー |
| clientドキュメント | 63 / 1バイナリー |
| Node.js無しPATHでのコンパイル済みclient試験 | 804 / 62バイナリー |

F67の原典合成試験では独立2 JVMでカーソル閉鎖F0/F2およびdescriptor/RPB/保存結果削除の要求全体を確認した。通常検証は独立literalと所有したループバックTCPを使い、Java・vendor・Node.js・実ホストは不要。

順序付き明示応答、既知閉鎖による無通信の回収、Queryの再実行、CALLのclose→next、落としたcaller tokenのclose_all、操作frame上限超過時の全体NotSent、foreign/stale、負RC・未知CP・timeout・future破棄を検証した。途中失敗では前までの確認と最後の診断を保持し、会話所有者が生きたままpeer EOFになり、解放済みでない番号の再利用はない。EndJobは明示資源掃除やcommit/rollbackを送らず、リモート終了ackも主張しない。

6件の意味変異を各通常テストの実行時失敗で捕捉し、ソースを復元してから両OSの通常行列を実行した。最初に試した副次的なUnknown分岐の単独変異は先行検査で拒否されたため検出数に含めず、実行ごとのUnknown検査に対する変異を対象とした。Windows GUI、native実機SQL、F2/1e01/1f01の実ホスト応答は未確認。

## 正式test R1で実行したもの

対象は実装コミット `4750a41`。Cargoの通常検証をLinuxとWindowsネイティブMSVCで実行しました。すべて失敗・ignored 0件です。

| 検証 | Linux 件数 / バイナリー | Windows 件数 / バイナリー |
|---|---:|---:|
| workspace default / all-targets | 982 / 105 | 981 / 105 |
| workspace client / all-targets | 1242 / 107 | 1241 / 107 |
| hostserver defaultドキュメント | 49 / 1 | 49 / 1 |
| コンパイル済みhostserver client・Node.js無し | 804 / 62 | 804 / 62 |

オフライン固定依存の `cargo build --workspace`、SCS examples、hostserver client examples、`cargo clippy --workspace --features ts5250-hostserver/client --all-targets -- -D warnings` を両OSで実行し、整形検査も通過しました。通常テストは `cargo test --workspace --all-targets` のdefaultとclient有効構成、ドキュメントはhostserverの `cargo test --doc` です。Node.js無しの試験はビルド済みバイナリーをLinuxの空ディレクトリーとWindowsのSystem32のみのPATHで直接実行しました。

default/clientのOS間でテスト名と出現回数を照合し、Linuxのみの1件が既存のUnix限定 `symlinks_and_special_files_are_rejected_in_permitted_trees` であることを確認しました。T8の同じ最終実装でclient有効時のドキュメント63件も両OSで合格済みです。正式testの集計6152件は表の実行件数の合計で、構成別とPATH制限付きの再実行を含み、T8のドキュメント・build・lint・smokeは加算していません。

証跡は `verification/formal-r1-linux.json`、`verification/formal-r1-windows.json`、`verification/formal-r1-platform-difference.json` です。

## 受け入れ基準ごとの判定

| 基準 | 子03の判定と引き継ぎ |
|---|---|
| AC1 | 合格。既存の認証済み接続から明示的に引き渡すnative APIと、statement/resultの操作範囲を確認しました |
| AC2 | この子の合成・ループバック範囲で合格。属性、prepare、Query/Change/Call、fetch・最終行・複数結果、診断と部分結果を確認しました。実機での照合は06と親で行います |
| AC3 | この子のscalar連携範囲で合格。NULL、型・方向、精度、変換不能、既知/未対応の境界を既存codecと結線しました |
| AC4 | 04へ引き継ぎ。行のraw LOCと出力markerの明示Unsupportedまでを確認しました |
| AC5 | この子の期限・接続終了・明示解放範囲で合格。未送信、送信後不明、既知閉鎖、部分cleanupを区別し、再利用拒否を確認しました。transaction/取消は05で行います |
| AC6 | この子の範囲で合格。共有返信、実容量、累積work、同一期限と世代付き資源、入力前検査を通常回帰とタスクごとの意味変異で確認しました |
| AC7 | 両OS・Node.js無し・起動の証跡を06と親に引き継ぎます。native実機対照と公開手順はそこで扱います |

## 失敗の証跡

このラウンドでは失敗が発生していない。

## 起動確認（smoke）

今回の追加はRustライブラリーの入口です。既存5本を使用し、SQL用のコマンドライン入口は06で追加します。Linuxでは専用Xvfbを起動し、検証後に終了しました。

```text
smoke: 20261117-native-hostserver-database/03-statement-client
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-hostserver-database に刻みます
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 5 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.615s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

既存のWebKit API非推奨警告が出ました。5コマンドはexit 0で完了しました。

## 未検証の穴（skip / 環境不足）

- 04にLOC資源の登録・寿命・有界stream、05にtransaction/取消、06と親にSQLの実機比較と統合を引き継ぎます。close F2、1e01、1f01への明示応答は実機未確認です
- 親F59の初回Source試験は詳細未分類でリモート状態が不明です。別条件の成功後も、初回の状態は未確認です
- Windowsの入力desktopはScreen-saverで、通常画面のフォーカスと実入力は未確認です。SCSのOS印刷・IME・clipboardと実ホストTLS、長時間運用、macOS実機も未確認です

## T10: 属性交換の後段での診断保持

正式reviewの差し戻しを修正しました。Linux・Windowsネイティブのclient全ターゲットで各805件、62バイナリーが成功し、両OSのClippyと整形検査を通過しました。失敗・ignored 0件。実行結果は `verification/t10-linux.json` と `verification/t10-windows.json` に記録しました。

通常回帰は有効な属性とFull SQLCAを受信した後、3つの走査予算境界で最新の診断とReplyReceived、先行交換1件、接続閉鎖を確認しました。別のループバックでは同じ絶対期限を返信解析後に満了させ、診断が接続所有者の破棄後も読めることを確認しました。実ストリームが解析後のfinishで欠ける防御分岐は個別に発生させていません。

診断の破棄2箇所と返信受領の分類後退を個別に適用し、通常回帰の実行時失敗で3件とも検出しました。ソースを元のバイト列へ戻してから上記行列を実行しました。独立点検R1は指摘0件です。変異の証跡は `verification/t10-mutations.json` です。

## 正式test R2で実行したもの

対象は実装コミット `cafdb0c`。Cargoの通常検証をLinuxとWindowsネイティブMSVCで実行しました。すべて失敗・ignored 0件です。

| 検証 | Linux 件数 / バイナリー | Windows 件数 / バイナリー |
|---|---:|---:|
| workspace default / all-targets | 982 / 105 | 981 / 105 |
| workspace client / all-targets | 1243 / 107 | 1242 / 107 |
| hostserver defaultドキュメント | 49 / 1 | 49 / 1 |
| コンパイル済みhostserver client・Node.js無し | 805 / 62 | 805 / 62 |

オフライン固定依存の `cargo build --workspace`、SCS examples、hostserver client examples、`cargo clippy --workspace --features ts5250-hostserver/client --all-targets -- -D warnings` を両OSで実行し、整形検査も通過しました。通常テストは `cargo test --workspace --all-targets` のdefaultとclient有効構成、ドキュメントはhostserverの `cargo test --doc` です。Node.js無しの試験はビルド済みバイナリーをLinuxの空ディレクトリーとWindowsのSystem32のみのPATHで直接実行しました。

default/clientのOS間でテスト名と出現回数を照合し、Linuxのみの1件が既存のUnix限定 `symlinks_and_special_files_are_rejected_in_permitted_trees` であることを確認しました。公開APIのclientドキュメントはR1時点で両OS63件を確認済みです。正式testの集計6156件は表の実行件数の合計で、構成別とPATH制限付きの再実行を含み、T8のドキュメント・build・lint・smokeは加算していません。

証跡は `verification/formal-linux.json`、`verification/formal-windows.json`、`verification/formal-platform-difference.json` です。

## 受け入れ基準ごとの判定

| 基準 | 子03の判定と引き継ぎ |
|---|---|
| AC1 | 合格。既存の認証済み接続から明示的に引き渡すnative APIと、statement/resultの操作範囲を確認しました |
| AC2 | この子の合成・ループバック範囲で合格。属性、prepare、Query/Change/Call、fetch・最終行・複数結果、診断と部分結果を確認しました。実機での照合は06と親で行います |
| AC3 | この子のscalar連携範囲で合格。NULL、型・方向、精度、変換不能、既知/未対応の境界を既存codecと結線しました |
| AC4 | 04へ引き継ぎ。行のraw LOCと出力markerの明示Unsupportedまでを確認しました |
| AC5 | この子の期限・接続終了・明示解放範囲で合格。未送信、送信後不明、既知閉鎖、部分cleanupを区別し、再利用拒否を確認しました。transaction/取消は05で行います |
| AC6 | この子の範囲で合格。共有返信、実容量、累積work、同一期限と世代付き資源、入力前検査を通常回帰とタスクごとの意味変異で確認しました |
| AC7 | 両OS・Node.js無し・起動の証跡を06と親に引き継ぎます。native実機対照と公開手順はそこで扱います |

## 失敗の証跡

このラウンドでは失敗が発生していない。

## 起動確認（smoke）

今回の追加はRustライブラリーの入口です。既存5本を使用し、SQL用のコマンドライン入口は06で追加します。Linuxでは専用Xvfbを起動し、検証後に終了しました。

```text
smoke: 20261117-native-hostserver-database/03-statement-client
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-hostserver-database に刻みます
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 5 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.572s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

既存のWebKit API非推奨警告が出ました。5コマンドはexit 0で完了しました。

## 未検証の穴（skip / 環境不足）

- 04にLOC資源の登録・寿命・有界stream、05にtransaction/取消、06と親にSQLの実機比較と統合を引き継ぎます。close F2、1e01、1f01への明示応答は実機未確認です
- 親F59の初回Source試験は詳細未分類でリモート状態が不明です。別条件の成功後も、初回の状態は未確認です
- Windowsの通常desktopは確認でき、別途launcherの起動・終了5ケースが通りました。SCSの実入力／フォーカス検証は2回とも中断しました。OS印刷・IME・clipboard、実ホストTLS、長時間運用、macOS実機は未確認です
