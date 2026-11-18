# 決定記録: SQL pure wireとformat

## D1: 親T2のpure codecだけを直列に分解する

- 背景: 親のsplitとscope/依存は凍結済み。01は正式reviewを通過し、scalar/limits/secret raw/cell/container契約を提供する。02は再splitせずwire/attributes/diagnostics/RLE/metadata/row/LOB wireを担当する
- 決定: 共通envelope→attrs/operation request→diagnostics/RLE→metadata→output/input row→LOB payloadの順で依存を記述する。各taskは合成bytesで単独検証し、独立点検/両OS/strict/秘密scan/local commit/cleanの後に次へ進む。I/O/session registry/remote token/stream decoder/実機probe/UI公開は兄弟03以降へ残す
- 根拠/訂正: 親C3/F45の固定部は共通20＋SQL20、CP開始40である。元C3の40byte template表現を実装へ持ち込まない。CP番号は方向とoperationごとに意味が異なるため単一のグローバル意味enumにしない
- 所有の注意: 01 RawRegion::sliceはscalar viewのValueBytes cap。logical CP/SQLCA/metadataの非scalar rangeをこのcapへ押し込まず、必要ならT1で元backingのFrame/Expanded/Row capとsame-ledger header課金を守るcrate-private range admissionだけを追加する。public scalar sliceを弱めず、複製backingや無課金Arc抽出を作らない
- 影響: rootがactual一次資料を確認し、別contextは内部整合だけを点検する。schema/field names/unknown tailをrawで保持する際もchecked span/retained/workを省略しない。親のlive/GUI統合や旧program親の留保を当子で完了にしない

## D2: 9taskの内部整合点検を通過し、T1へ進む

- 証拠: formal tasks doccheck R1は指摘0、coverage --strictはdesign/tasks各7/7・gap0。これは家族全体の機械的被覆で、未実装の兄弟scopeやAPIの完成を意味しない
- 決定: tasks_planned=9/tasks_anchored=9でCLI承認する。T1を最初に実装し、Root原典F45と共通Headerを使う。T2以降もrootが該当actual classの実methodを確認し、未知を推測で埋めない
- 理由/代替: 親scopeを再分割せず、純粋codecの検証可能な単位へ刻む。T1一度でSQL consumer/liveまで作ることも、旧Node protocol/APIを維持することもしない
- 影響: task計画/原典訂正をstrict/明示stage/秘密scan/local commit/clean後にcodingへ移る。各taskの両OS/点検/commit直列規則と次子03へのreview依存を維持する

## D3: T1のu64 bitmap案を実装前に破棄し、共通writerへ最小のallocation-free seamを置く

- 根拠: root再直読/F46とSource pure2fresh sentinel。ORS bitmapはoffset20のu32であり、request24..28の空間からu64と推定する未実装案は誤りだった。reply old/RLEの方式はnegotiated modeとflagを併用し、別header bitを創作しない
- 決定: bitmap u32、reserved24..28はnativeで0初期化。Source constructor同様に単一RPBを28/30/34へ複製し、based-on ORS32/descriptor36は別fieldとする。reply+30はopaque u16 getter値として保持し、echo/result数にしない
- 共通seam: generic wire writerを複製しないため、既存wire.rsへcrate-private count/encode_into helperを最小追加し既存encode_frameも同じ核を使う。公開generic error意味と受理集合は変えず、短outはSQL adapterで閉じたOutputTooSmallへ扱う。旧Node互換のためのrefactorではない
- 所有/予算: requestはcorrelation0から狭いNonZeroU32 patch seam、replyはHeader/FrameViewを再用しindices/元raw/headerを各課金する。受信前work.frameは後続03 caller責務で、pure parseが二重計数しない契約を明記する
- 影響: T1対象にgeneric writer利用側の回帰を含め、適切な両OSdefault/client全hostserver packageと必要examplesを検証する。authorは内部codeだけを編集し、原典/実機/OS/Cargo/承認/commitはrootが担う

## D4: shared writerのallocation-free契約を既存test observerで確認する

- 背景: T1は共通encoderをcount/emitへ切り出し、SQLのcaller buffer経路が未課金のscratch allocationをしない必要がある。byteの正常結果だけでは余分な内部allocationを検出できない
- 決定: tests/numeric_allocation.rsの既存thread-local System観測を再利用し、SQL RequestPlanのnew/count/成功emit/短out拒否の範囲でallocation0を反証する一件を追加する。観測setupのWorkBudget等は測定前に作り、assert formattingは測定後に行う
- 理由/代替: allocator observerやunsafeコードを複製・製品へ導入しない。libのforbid unsafeは維持し、数値の既存oracleも残す。隠れたscratch Vecを足す意味変異でこの新oracleが失敗することを確認する
- 影響: T1対象に既存allocation試験を追記し、独立R2で追加fixtureを含む差分を確認する。編集前の371/client518行列を最終合格へ混ぜず、追加後snapshotで両OS/復元後結果を採る

## D5: T1の最終検証を分離記録しlocal commit後T2へ進む

- 証拠: verification/t1-{linux,windows,mutations}.jsonとt1-result.md。最終両OS default372/client519・doc24、compiled Node無し各519、clippyとexamples成功。Linux初稿371/518は最終に含めない。rootが10変異のruntime失敗とsource完全復元を確認した
- 決定: T1完了だけをチェックし、formal coding/test/review承認は全9task後に行う。独立R1/R2各0は内部点検、Source F45/F46はrootの別一次検証。受信/実SQL/GUI完了を補完しない
- 影響: strict・明示stage・秘密scan・local commit成功とclean確認の後、T2 actual属性methodのroot確認と実装へ進む。Windows入力desktopはscreen_saverのため既存program GUI保留は未完了のまま維持する

## D6: T2属性を明示native値とstrict/opaque返信へ分離する

- 根拠: 親research F47。actual setter/getter・Source pure2freshと別実機retrieve2freshをrootが確認。reply prefix2byteは実機でserverCCSIDと不一致のためCCSID解釈を破棄する。末尾2byte未設定のfunctional requestはnative0初期化、Source pooled bytesを写さない
- 決定: typed native subsetをstack CPからT1 planへ渡す。replyは元ordered envelopeを所有しunknown/duplicateを失わず、最小116＋signed schemaLenの全spanを検査する。clientFunctionalはcaller明示、ISO/extended/trueauto広告は要求値でありhost能力確認済みを意味しない
- native制約: decimal precision1..63、scale0..precision、minimum divide scale0..63。divide<=scaleをSource由来として追加しない。input locator not-held D5とpersistence1の確認済み値だけを持つ。短形114の対応は未確認で、成功値を補わない
- 影響: T2内部実装を委譲し、一次/実機/Cargo/両OS/意味変異/工程記録はrootが担う。後続03 openが各ack/能力を実際に検査するまでnative open成功と書かない

## D7: T2の要求はborrow plan、scratchはcall内、allocation観測は既存observerへ足す

- 背景: 初稿の固定encoded scratch所有は長期ownerの課金根拠を持たなかった。T1 RequestPlanは借用なので同じではない
- 決定: AttributeRequestはcaller settingsのborrowだけを保持し、毎count/emitでZeroizing固定stack scratchを作り全passをworkへ課金する。owned要求はT1のlease付きownerへ集約する。replyのinlineと実index capacityは元rawと同じledgerへ計上する
- 検証: rootが既存numeric_allocation observerへ属性plan/count/成功emit/短out拒否のallocation0 oracleを追加する。新しいunsafe/observerやruntime依存は導入しない。task対象と独立点検範囲へ同fixtureを追加する
- 影響: rootが実装中に見つけたrequest padのtab/CR/LF受理とreply padの数字化は、作者がstrict client-space/server-four-digitsへ修正した。これはformal taskcheck開始前の調整であり独立点検の指摘件数へ混ぜない。初稿8test成功と最終observer追加後の行列を区別する

## D8: T2負schemaLenのoracleを別の拒否理由から切り離す

- 事実: 初稿合成8testとobserver3testは成功、両Linux381/528・doc27も成功した。しかしroot変異7番目のi16→u16がruntime成功した。元fixtureは負値を短recordへ置いており、unsigned解釈でも範囲不足で拒否されるので符号を反証しなかった
- 決定: i16 MIN/-1の両方に65535byteの後続を与え、unsignedなら安全range内に入る条件でInvalidLengthと全leaseの解放を要求する。テストで実装の誤りを検出できるまで最終合格と書かない。初稿結果はverification/t2-initial-{mutations,linux}.jsonへ分離する
- 影響: rootが最終10変異と完全復元後の通常Linux/Windowsを実行し、追加oracleを独立R2に含める。Source/実機の成功やR1の0件をこの符号検証の代替にしない

## D9: Windows Node無し再実行の既存Program peer失敗を成功へ丸めない

- 事実: T2最終Windowsの通常default381/client528・doc27とbuild/clippyは成功したが、compiled Node無しrunはprogram_probeのExtra reply peerで停止した。次要求のheader後body read_exactがConnectionResetとなった（verification/t2-initial-windows.json）。SQL属性の新試験は成功しているがWindows全合格とは書かない
- 原因の確認: tests/program_probe/fault_peer.rsのExtra枝はstale terminalを先送りした直後、次の要求を完全受信すると仮定してpeer::requestを呼んでいた。対象契約はPossiblySentであり部分送信/切断が許される。閉鎖/不正byte/timeoutを区別した上で、このtest peerを修正する必要がある
- 決定: T2未完了の差分を明示pathsでstashへ一時退避し、独立したfull×autonomousの補正workを直列で完了/コミットする。その後T2を復元し、適切な両OS検証を完了する。T2のtaskcheck上限をR3で迂回せず、補正差分は別workの独立点検へ通す
- 探索: T2に想定外のProgram test peer探索が1件発生した。coding終了時のunplanned_lookupsへ加算する。GUI保留/remote/native SQL完了を補完しない

## D10: 独立補正のdeliver後にT2をbyte同一で復元し両OSを再検証する

- 証拠: 20261117-program-extra-reply-peerのtask2c21a62、正式test/review/deliver20172de。補正は単一Program test peerのみ、両OSProgram24/Node無し24・8変異、Linux372/522/doc24とsmoke5、独立review0。T2のproduct/test4fileはstashからbyte同一で復元した（verification/t2-restoration.json）
- 決定: T2 R1/R2で確認した属性code/oracleを変更せず、別review済みpeer補正を含む最終Linux/Windows full package/Node無しを再実行する。古いLinux528結果はverification/t2-before-peer-correction-linux.jsonへ分離する
- 影響: 新Program oracle3件のためclient件数が変わるが、実際の最終結果から数える。T2の10変異証拠は同一T2 sourceへ適用したものとして維持する。R3点検や上限増加を作らず、Source原典/実機結果をnative SQL成功へ広げない。unplanned_lookups加算1を維持する

## D11: T2の最終両OS検証を揃えてlocal commit後T3へ進む

- 証拠: verification/t2-{linux,windows}.json。別review済みProgram peer補正を含む最終両OS default381/client531/doc27、Node無し各531、examples/clippy/fmt成功。T2 Source/oracleはR2からbyte同一で、10変異と補正workの8変異を各scope別に記録した
- 決定: T2完了だけをチェックし、strict/明示stage/秘密scan/local commit/clean後にT3へ進む。各初稿/生存変異/Windows失敗の履歴を保存し、件数の重複加算やR3の上限迂回をしない
- 影響: Source属性retrieve2freshとnative pure codec成功はnative SQL open/liveやWindows GUIの完了ではない。子02の正式coding/test/reviewは全9task後、Program親GUIと全移行の残taskは継続する

## D12: T3はoperation別のnative要求と明示text modeへ分ける

- 根拠: 親F48のactual setters/Source pure2fresh、F19/F37の別実機経路。short/extendedのhost byte長、RPBとORS based-onの区別、追加SQLCA classを確認した。Source高位no-reply/SQL tokenizer/無効CCSIDの既定化をコピーしない
- 決定: SqlTextはcaller UTF8とcodec/modeを明示し、必要なprefixを含むencoded payloadを有界secret ownerへ一度だけ作る。UTF8/hostbyte/実capacityとowner/workを課金し、一般count/emitでは隠れたheap scratchを作らない。名前はopaque native text owner/borrow、jobは26byte opaque入力として保持する
- request構造: 低位handleはwire値でありremote権限ではない。Native client registry/寿命/1..9998割当てとtokenは03へ残す。statement kindはChange1/Query2/Call3のみ、0/6/unknown分類を明示拒否、本文の字句解析はしない。operation別builderはCP文脈を分離しT1 plan/owned requestへ結線する
- seam: descriptor/parameter rowの意味検証・producerはT6/T8。T3では必要最小のcrate-private bounded raw payload seamだけを用意し、publicな未検証row/format入力や旧Node adapterを作らない。LOB本体はT9、取消のjob/context/gate/実送信は05へ残す
- 影響: authorは内部API案を先にrootへ返し、一次/実機/Cargo/OS/意味変異/承認/commitはrootが担う。T2の想定外探索1件をcoding終了metricへ加算する規則を維持する

## D13: 低位handleとclose reuseの意味を縮約しない

- 根拠: T3 authorの実装前案にWireHandle1..9998を適用する案があったが、親scopeではその範囲は03Registryの通常RPB割当てである。descriptorや低位u16全体への範囲制限は未確認の類推になる
- 決定: wire handleはu16全bitsのopaque値とし、0を使うbootstrap/controlとstatement資源を高位で分ける。new native registryの割当/寿命を純粋codecへ混ぜない。Source JDCursorのF0/F1/F2はcloseの三つの異なる選択肢として持ち、boolへ丸めない
- 影響: getMoreResultsのF2→open-describeというSource手順をF48に追記し、三値のpure2freshを更新した。純粋byte成功で実機のmulti-result寿命/ackを確認済みとしない

## D14: T3のSource実行側文脈と所有を実装点検前に補う

- 事実: rootがactual実行側を再直読し、初稿のdescriptor RPB0固定/marker descriptor無し/block無し、RPB名指定不足、openへのtransaction hold混入とblocking、scalar先行prepare順を訂正した。初回のroot fact briefingはsetter表中心で、実行側の3830/marker指定まで閉じていなかった。これをauthorの内部レビューやSource未確認の許容で埋めない
- 決定: descriptorはstatement RPBと別handle、markerはdescriptor＋rawrow＋3814=0、named RPBの口を用意。通常openは3830/D5・scroll0・kindで、380fはtransactionだけ。prepareはSourceのtext/kind/option順へ固定stackで並べる。Source pure2freshも更新してF48へ根拠を記録する
- 所有: CancelJob固定arrayの長期所有を「heap無しだから無課金」にせずhost26byteのborrowへ変更、count/emit内だけのZeroizing30byte scratchへ集約する。private format/row入口をboundedへ改名しsemantic検証済みの印象を避ける。SqlText/SqlNameはUTF8len/hostlenの非秘密metadataを持ち、新policyでも毎使用のcapを再検査する
- 影響: 全てformal taskcheck前のroot原典/内部確認と調整で、delegated findingsへ混ぜない。T3 authorは同3fileのまま再凍結し、rootがCargo/fmtと独立点検/両OS/反証を開始する。変更は純粋native contractであって旧Node互換ではない

## D15: T3のcaller-buffer境界を既存allocation observerで反証する

- 背景: text/nameは明示creation時に課金済みallocationを持つが、その後のplan/count/emitに隠れたjoin bufferを作るとretained/work admissionを迂回する。CancelJobはborrowとstack scratchだけである
- 決定: 既存numeric_allocation observerへprepare(text)/named RPB(names)/cancel(job)とshort out拒否のallocation0 oracleを追加する。text/name ownerの作成とWorkBudget setupは測定前、assert formattingは測定後。observer/unsafeを複製しない
- 影響: task対象と独立点検に同fixtureを加える。作者の初稿11operation test＋内部private seam成功と、observer追加後の最終行列を区別する。rootが意味変異/復元後と両OSを確認してからT3をcommitする

## D16: T3 R1の予算再検査と独立owner課金oracleを修正する

- 事実: delegated R1はmust1/should1。T3初稿の通常testsは通ったが、private MarkerRowの別policy再使用で現在のRowBytesを迂回でき、owner課金oracleもinline費用を独立に見ていなかった。指摘2件をCLIへ修正前に記録した
- 決定: marker使用時の現RowBytes照合と、Frameを大きく保った小RowBytesでのLimit/出力不変テストを加える。SqlTextはnative sizeof＋actualcapacity＋ENTRYを独立期待値に含め、実装getterだけの一致を根拠にしない
- 影響: authorが同scope内のcode/testだけを直して凍結する。rootがそれぞれの不正を再導入した意味変異のruntime失敗、復元後の通常/両OS、R2を確認するまで最終合格にしない。初稿13lib/11operation/4allocationの成功は変更後へ補完しない

## D17: R2後のroot一次最終照合でrollback/cancel ORSをSourceへ揃える

- 事実: actual JDTransactionManagerはcommit82000000/rollback80000000、ConnectionImpl.cancelは80000000だった。T3初稿はcontrol要求へ一律82000000を付け、既存testもこの差をassertしていなかった。Sourceと異なる追加bitがhostで許容されると推測しない
- 決定: rollback/cancelを80000000へ揃え、操作別の独立bitmap oracleを追加する。Linuxの395/545/doc30という訂正前成功はverification/t3-before-final-bitmap-linux.jsonへ分離する。Source一次照合はrootの責務で、delegated R2の0件へこの訂正を遡及しない
- 影響: taskcheck上限2をR3で迂回せず、R2後のこの最小code/assertion差分は正式60 reviewで独立確認するよう引き継ぐ。rootは追加2変異を含む最終20変異と復元後両OSを実行する。現時点ではnative SQL/transaction/cancel効果を検証済みとしない

## D18: T3の最終両OS検証後にlocal commitしT4へ進む

- 証拠: verification/t3-{linux,windows,mutations}.json。最終bitmap訂正後の両OS default395/client545/doc30、Node無し各545（55binary）、examples/clippy/fmt成功。20意味変異はすべてruntime失敗しsource完全復元を確認した
- 決定: T3を完了としてstrict/明示stage/秘密scan/local commit/clean後にT4へ進む。R1 must1/should1を修正しR2は0件。D17のR2後bitmap差分は正式60 reviewへ独立確認を引き継ぐ。上限増加やR3で迂回しない
- 影響: Source pure2freshとnative synthetic成功はnative SQL実接続・transaction効果・cancel完了・Windows GUIの証拠ではない。これらの未完了境界を保持し、02全9task後の正式coding/test/reviewと全体移行を継続する

## D19: T4は診断を主dataと併存するsecret raw ownerとして実装する

- 根拠: 親F49のactual SQLCA/message原典・独立pure2fresh・正常/警告/構文エラーの実機2fresh。SQLCA基点/空形/Source合成値/複数診断を確認し、未知shortやmessage opaque prefixの意味は未確認のまま閉じる
- 決定: DiagnosticReplyは既存envelopeを消費し、同ledgerのsizeof＋actualcapacity＋entryを課金した順序付き索引だけを持つ。Empty/Full/UnsupportedShortとNoDataを明示し、fullのspan/signed長を先検査する。SQLSTATE/本文はexplicit borrow/strict caller-buffer変換だけで、閉じたlocal errorへ外部causeを入れない
- 影響: 主data・unknown/duplicate/tailとhost class/signed RCを保持し、warning/EOF/update count/Readyの高位判定は03へ残す。authorは内部実装3fileのみ、rootがSource/live/Cargo/fmt/両OS/変異/承認/コミットを担う。T3のR2後差分D17は正式60 reviewの確認対象として維持する

## D20: T4 R1の現在policyと不正SQLSTATE変換workを修正する

- 事実: 初稿Linux targeted15lib/10diagnosticは成功したが、独立R1はmust2。現在physical capの再照合漏れと、不正非ASCII stateがUTF8へ展開される時の変換work不足を指摘した。CLI report2を修正前に記録した
- 決定: DiagnosticReplyの索引確保前にcurrent backing capを検査し、stateのcount/厳密5byte検査/emitを送信前と同じく段階的に課金する。別policy/不正展開/拒否原子性を独立oracleにする
- 影響: authorは同3fileの最小修正で再凍結し、rootが該当不正を再導入したruntime失敗・復元後通常/両OSとR2を確認する。初稿成功を修正後へ補完せず、parentのnative SQL/GUI統合は別に残す

## D21: T4の独立予算oracleと反証を分けて記録する

- 根拠: R1修正ではparse全rawのcurrent physical capを最初に照合し、非ASCII stateはcount後exact5拒否してscratch/emitへ進まなくした。別のroot観点では初稿text変換試験のOperationWork1が初回countしか見ないため、後続passの無課金を反証しなかった
- 決定: root観点はR1 findings2へ混ぜず、初期work1を明示して利用可能7/27/28（設定8/28/29）のoracleを追加する。前2は最初の7byte count通過後にLimit/出力不変、28だけが成功する。初稿・修正後targeted・18意味変異をscope別receiptへ残す
- 影響: R1の2不正と後続pass無課金を含む全18変異がruntime失敗しsource完全復元した。R2はこの最終diffを独立点検し、rootは復元後Linux/Windows full/Node無しを行う。native SQL/GUIや全移行の成功へ読み替えない

## D22: T4のClippy range構文指摘をR2後の同値修正として記録する

- 事実: final Linux default408/client558は成功したが、Clippy -D warningsが連続3値のOR patternをmanual_range_patternsとして拒否した。初回matrixの失敗と既存18変異receiptをverification/t4-before-lint-correction-*へ保持する
- 決定: message dispatchの3801|3802|3803を同じ集合3801..=3803へ置き換える。lint抑制を足さず、rootが最終18変異/復元後Linux/Windowsを再実行する
- 影響: delegated R2の0件へ修正を遡及せず、この1行構文同値差分は正式60 reviewへ引き継ぐ。R3や上限増加を作らない。product意味/公開APIを変えず、初回Clippy失敗を成功で上書きしない

## D23: T4最終両OS証拠を確定しlocal commit後T5へ進む

- 証拠: verification/t4-{linux,windows,mutations}.json。両OS default408/client558/doc33、Node無し各558（56binary）、examples/clippy/fmt成功。最終18変異はruntime失敗/完全復元を確認し、初回Clippy失敗は別receiptへ保持した
- 記録補正: rootのscratch receipt collectorをT3から複製した際、保存先だけT3のままで一時上書きした。T3 receiptをHEAD原文とbyte同一に復元しgit diff0を確認、collectorをT4保存先へ修正して現在の実行logからT4 receiptを再生成した。コード/テスト結果は変更していない
- 決定: R1 must2を修正しR2は0件。R2後の1行同値lint修正D22は正式60 reviewへ引き継ぎ、T4をチェックしてstrict/明示stage/秘密scan/local commit/clean後T5へ進む。R3や上限増加は作らない
- 影響: Source pure/live2freshとnative syntheticのscopeを分け、native SQL接続・GUI・全移行の未完了を保持する。子02全9task後の正式coding/test/reviewと親統合は引き続き必要

## D24: T5は課金済みcanonical requestとphysical/logical replyの所有を分ける

- 根拠: 親F50のactual Source手順/bytecode/境界pure2fresh、既存OwnedRequest/RawRegion/ReplyEnvelopeと直近consumerをrootが確認した。T5 anchorだけではraw()をledger/backing/capに使う属性・診断consumerの結線先まで特定できず、想定外探索1件を追加する（T2の1件と合わせcoding終了時unplanned_lookups=2）
- 決定: requestは既存typed builderが明示的に作る課金済み未bind OwnedRequestをborrowしたRequestEncodingでpolicy変換し、hidden plain joinや旧Node adapterを作らない。最終ownerは元ownerの同ledgerへ課金し、両ownerの同時保持を数える。plain既定/RLE optinとreply要求bitを分け、count/calleremitはheap無しのkernelを使う。元logical requestは既存Frame capを超えて圧縮で迂回させない
- reply所有: raw()/header()/template()はphysical契約を維持し、expanded logical_raw()とCP index参照を分ける。両rawを同ownerで保持し、current capの集中checkを属性/診断のproducerへ結線、診断textはlogical backing kindを使う。headerのunknown/compression bitsを捨てず再帰dispatchを避ける。Sourceで拒否を2fresh確認したdeclared0 compressed replyはInvalidLength、codecのempty/zero-countとは分ける
- allocation: RawRegionにcrate-private precharged allocate_with核を作りcopyと共有する。展開先のrequested/actualcapacity/native headerを予約してから短いmutable sliceだけをfillし、失敗時はpayload消去後leaseを解放する。public mutable/extractionや未課金temporary Vecを作らない
- 影響: T5対象へ7file（新rle/test、wire/cell/mod、attributes/diagnostic最小同期）を明示しauthorを直列で進める。scope/ACは親T2のpure wireのまま、原典/OS/Cargo/fmt/変異/点検/承認/commitはrootが担う。子02全task後のcrossと正式60 reviewへT3 D17/T4 D22の後続独立確認も残す

## D25: T5のSource RLE liveとnativeの検証範囲を分ける

- 根拠: 親F51のactual connection送受信/属性選択とSource read-only live最終2fresh。各runのRLE要求/返信1、4000 ASCII文字の完全一致/後続定数照会/local closeを確認した。初稿metadataのbytes/characters混同は初稿receipt保存とlabel訂正後の最終2freshで解消した
- 決定: pure kernel/wrapper契約のF50と実ホストでSourceが圧縮を使ったF51を別証拠として持つ。T5通常testはACS/Java/Node/実機へ依存させず、独立synthetic oracleで全boundary/owner/work/失敗原子性を検証する
- 影響: native SQL/RLE実接続は06/親統合へ残す。Source local mode設定をserver能力の普遍的な保証とせず、default plain/明示policy/old-VLF UnsupportedのD24を維持する

## D26: Windowsの通常saver終了通知の受理をGUI復帰と数えない

- 根拠: verification/t5-desktop-unavailable.json。rootは既存の解除試行許可内で、Microsoft DefScreenSaverProc/EnumDesktopWindows文書を確認し、現在のScreen-saver desktop上で識別したsaver window1件だけへWM_CLOSEを一度送った。通知は受理/error0だったが、500ms後と追加read後もdesktopはscreen_saverだった
- 決定: 認証・ACL・画面保護policyを変更せず、この経路を反復しない。GUIをskip/passへ変えず、既存の解除回答待ちを重ねて質問しない。独立して進められるnative pure作業を継続する
- 影響: これはT5受入試験やWindows GUI成功の件数へ加算しない。Program親と全体移行のGUI未完了を保持し、通常desktopへ戻った証拠が得られた後に現snapshotの正式統合検証を再開する

## D27: T5のtask検証はSQL全suiteと両feature/OSへ絞り、全packageは正式testで行う

- 根拠: T5の変更はdatabase配下と対応するtestsのみ。RawRegion/OwnedRequest/ReplyEnvelope/DiagnosticReplyのsrc参照はdatabaseの5fileに閉じ、Program/client transportの実行経路を変えないことをrootがrgで確認した。tasksの方針は両OS default/client型検査・Node無しの独立syntheticである
- 決定: T5はlib＋全database_*＋numeric_allocationの11integration target（計12binary）をLinux/Windowsそれぞれdefault/client/compiled Node無しで実行する。client all-targets Clippy/examples、全doc/fmtを併せて型・公開面を検査する。初回targetedとClippyをR1前に行い、通常lint修正を点検後へ持ち越さない
- 影響: receiptはSQL library scopeを明記し、T4以前のfull package件数と混ぜない。全hostserver default/client all-targets・workspace/必要examples/smokeは子02正式testと親統合で行い、Program/TLS/GUIの受入をこのpure taskで代替しない。これは未実行のT5検証範囲の事前選択で、失敗testの選別やskipではない

## D28: T5は点検前のfixture制約違反とlintを修正してからR1へ渡す

- 事実: 初回targetedはlib18/属性8/診断11成功、RLE11成功/1失敗。ExpandedBytes557にRowBytes既定1MiBを残したfixtureがDatabaseLimits::newでInvalidInputとなり、RLE parserへ到達していなかった。初回client Clippyは固定2byte chunks_exact_mutをas_chunks_mutへ替える指摘で失敗した。verification/t5-initial-linux.jsonへ保持する
- 決定: Expanded557/558の拒否/正確境界を、Row/Value/Chunk各1という整合する独立policyで検査する。emitのchunk構文も同値に修正し、lint抑制を使わない。初回不正をR1 findingsへ混ぜず、通常targeted/Clippyの成功後にR1を開始する
- 影響: 他の選択target未到達や未実行の行列を合格としない。authorは同7file scope内の最小修正だけを行って再凍結し、rootがCargofmt/通常検査・独立点検・反証を進める

## D29: T5 R1の現在LogicalCodepoints上限をpolicy変換で再検査する

- 事実: Linux事前SQL行列121/160/doc34/Node無し160とClippyは成功したが、独立R1はmust1。旧policyの2CP canonical requestをLogicalCodepoints1のworkへ渡すとpolicy変換のcount/emit/ownedが成功した。CLI report1を修正前に記録した
- 決定: trusted canonical ownerの元logical CP数を現在capと照合し、plain/RLE双方・count/emit/ownedで出力不変/retention不変を検証する。物理wrapperが1でも元logical2を上限1へ縮約しない
- 影響: root開始済みWindows行列が終了してからauthorへ同scope修正を依頼し、Cargo中の編集を避ける。修正前の両OS結果は初稿証拠に分離し、rootが不正再導入のruntime失敗/復元後の通常行列とR2を確認するまでT5は未完了

## D30: R1修正後のrequest予算分離をrootの独立oracleで補う

- 根拠: D24はcanonical requestのFrame capを維持し、reply展開用Expanded capを要求へ誤適用しない契約である。初稿の通常policyは双方の上限が大きく、pub rle::encoded_lenをcandidateに誤再利用する不正を検出できない条件だった
- 決定: R1のfindings1とは別のroot観点として、元2CP requestをFrame=actualcapacity/length、LogicalCP=2、Expanded/Row/Value/Chunk各1でPlain/RLEのcount/emit/ownedへ渡す成功oracleを同テスト内に追加する。candidate呼出しを誤ったpub entryへ変える意味変異も実行する
- 影響: R1修正後の通常SQL default122/client161/doc34・Clippy成功を確認した。初稿121/160を修正後へ補完せず、rootは反証と復元後の両OS/Node無し、R2へ進む

## D31: T5のcompile失敗をruntime反証へ数えず、29変異を確定する

- 事実: rootの19番目mutantがExactSizeIterator::is_emptyという不安定APIを使い、test実行前のcompileで失敗した。これを検出成功とせず初稿receiptへ残し、prod source全復元を確認した
- 決定: 注入側をlen()==0へ訂正し、同じ凍結sourceの既にruntime確認済み18件を保持したまま19〜29件を実行した。最終29件はすべてruntime test failureで、5対象sourceの完全復元を確認した。初稿compile失敗はverification/t5-initial-mutations.json、最終はt5-mutations.jsonで分離する
- 影響: R1 CP上限・root要求Frame/Expanded分離・calleremit work・Source閾値/flags・原物理raw/索引/同ledger/consumer capの不正を反証した。scope外の全プロトコル網羅やnative実機/GUI合格は主張せず、R2と復元後両OS行列を別に確認する

## D32: T5の両OS SQL行列を確定しlocal commit後T6へ進む

- 証拠: verification/t5-{linux,windows,mutations}.json。最終SQL lib＋全database/numeric_allocationの12binaryで両OS default122/client161、Node無し各161、全doc34、client examples/all-targets Clippy、fmt成功。29意味変異はruntime test failureとsource完全復元を確認、初稿fixture/lint/compile-only mutantとR1前行列は別receiptに残した
- 決定: R1 must1を修正しR2は0件。T5だけを完了にしてstrict/明示stage/秘密scan/local commit/clean後T6へ進む。current CP数/FrameとExpanded分離/caller出力原子性/元rawとexpandedの同ledger保持をnative契約として保つ
- 影響: この122/161はSQL限定scopeで全package件数ではない。全hostserver default/client all-targets、workspace/必要examples/smokeは子02正式testと親統合へ残す。Source F50/F51、Windows desktop未復帰、native SQL実接続/GUI未完了を各scopeのまま保持し、coding終了時unplanned_lookups=2と正式60のT3 D17/T4 D22引継ぎを維持する

## D33: T6は3形式と補助labelを別parseし、metadata原物と名前rangeを所有する

- 根拠: 親F52のactual全getter/mapper/consumerとpure2fresh。名前/labelの実際の追加CP/classはT6 anchorに無く、想定外探索を1件追加する（T2の1＋T5の1と合わせcoding終了時unplanned_lookups=3）
- 決定: MetadataReplyがfull envelopeと順序付きformat/補助groupを保持、DescriptorSetはsame-ledger raw view＋有界ColumnDescriptor/nested indexを所有する。native header/actualcapacity/global MetadataFields、role別Columns/Markers、全walkを課金し、文字はexplicit borrow/caller-buffer strict変換だけとする。欠落/emptyCP/count0headerを分け、raw SQLtype/precision/scale/CCSID/direction/opaque wordsを捨てない
- mapping: 全構造とfield spanを先検査してValueDescriptorの所有元へ委ねる。scalar以外のarray/variable/SQLDAは通常rowへ入れず、LOCはprivate metadataで03/04のremote authorityと区別する。未知scalarや非対応CCSIDは幅が安全に確定するときだけUnsupportedを保持する。contextは明示ISO/server CCSID、原物metadataとの別を保つ
- 名前: Superの先頭LLをname長に流用するSource欠陥とlast-winsは、独立情報欠落観測を根拠に再現しない。補助offsetはouterCP基点、Superはfield基点を分ける。context毎の既知CCSID aliasだけを解決し、unknown default/folding/trimmingを足さない
- 影響: authorはformat本体/配下とtest/modだけを直列実装し、原典/host/Cargo/fmt/OS/変異/独立点検/承認/commitはrootが担う。T7/T8/T9にはsealed layout/marker overlay/privateLOC metadata seamだけを渡し、入出力tokenやNode互換adapterを本体へ作らない


## D34: T6のimmutable metadata pointerへ未実証の非重複制約を足さない

- 根拠: 親F52のSource pure独立fixture2freshは、Superの2column同一name region、nested suffixの部分重複、固定record末尾未使用8byte内の空name CPをすべて受理した。原典のvariable offsetはfield相対であり、固定record表外・相互非重複という条件は無い
- 決定: authorの実装案にあった一律の領域非重複制約を採らない。signed offset/lengthのchecked親境界、各declared nested LLCPの完全境界、全logical index/MetadataFields/work課金を守ったimmutable viewにする。補助metadataも同じ有界参照方針とし、mutable aliasやrow DATAのoffset共有へ広げない
- 影響: shared/subregion/inline empty-nameを独立literal fixtureへ追加する。Super temporal headerのsigned4byteの順序も確認済み値で固定する。これはD33の範囲内の実装前明確化であり、Source独占表現の移植やnative SQL実機成功ではない


## D35: T6のSource実機prepareと検証helperの要求不足を分けて記録する

- 根拠: 親F53とverification/source-format-live*.json。Extended/Super各2freshは合成alias4列・整数/temporal型/ISO幅・input markerを実機で確認、作成したRPB削除ackとlocal closeも成功した
- 決定: 初稿helperのmarker要求bit不足による失敗は初稿receiptで保持し、原典commonPrepareBeforeの00800000を反映した最終4caseと混ぜない。原典の補助metadataが今回無かったことも未確認範囲として残す
- 影響: native T6は独立syntheticで検証し、native接続は03/06と親統合へ残す。Original/output marker/CALL/GUIの受入へ観測を広げず、通常testへJava/ACS/実機依存を作らない。想定外探索は既存アンカー内の再確認なのでD33の合計3を維持する


## D36: T6の事前行列で同値のpattern lintを修正してから独立点検へ渡す

- 事実: 初回Linux SQL行列はdefault153/client192（13binary、失敗・ignore0）が成功、ClippyのName(0|1|−1)に対するmanual_range_patternsで停止した。doc/Windows/独立点検を未実施のまま成功へ補わず、initial receiptへ残す
- 決定: Name(−1..=1)へ同値変換し、lint抑制を足さない。rootの事前確認でDescriptorSet単体にもfull physical/expanded frame上限とaggregate field/text MetadataFields容量を再検査させ、後続T7がreply外のpolicyへ渡す際の抜けを避ける。setはreplyからのborrowだけで、長さsnapshot以上のrawコピーを作らない
- 影響: 元の13binary SQL scopeをdatabase_format込みで両OS・両feature・Node無しに適用し、正式子test/親統合のfull package/workspace/GUIは未完了のまま維持する。これらは独立R1開始前の通常修正で、findingsへ混ぜない


## D37: T6 R1のLOC現在上限と参照の曖昧さを最小修正する

- 事実: R1はmust1/should1、CLI report2を修正前に記録した。Linux/Windowsの事前SQL153/192/doc38・Node無し192はLOCのcurrent ValueBytes3を試しておらず、この指摘の反証ではなかった
- 決定: LOCはscalarへ変換せず、初回と同じ非array物理幅のValueBytes上限を現在policyへ照合する。remote LOB maximumやhintはopaqueのままで巨大LOB全量をValueBytesへ課金しない。BLOB/CLOB/DBCLOB LOC4のexact境界と初回/再検査両経路を検証する。参照commentは親/子文書を明示する
- 影響: authorへ同scope最小修正だけを委譲し、原典/全行列/意味変異はrootが別に検証する。事前両OSreceiptは初稿へ分離し、R2と修正後行列までT6を完了扱いしない


## D38: T6の変換work oracleは後続passの無課金も反証する値へ強化する

- 事実: rootの意味変異は20件がruntime失敗したが、text emitの入力2pass課金を0へ変える21番目が生存した。最初のwork4では初期1＋count2の後に残る1が、誤ったoutput2だけの課金にも不足し、欠陥を反証していなかった。initial receiptを保存し、全5sourceの完全復元を確認した
- 決定: 本物の2byte name ABで、初期work1を含むoperation cap5/7/8は拒否・caller出力全不変、正しいcap9は成功を独立期待値で追加する。input後続pass2つとUTF8出力byteの全てが必要であることを、各課金を落とす意味変異で確かめる
- 影響: R1件数2へrootの追加観点を混ぜない。authorは同test内の最小assertion強化だけを行い再凍結する。全変異を修正後snapshotでやり直し、R2へ渡す前に不正再導入/復元成功を確認する


## D39: T6の最終24意味変異は修正後snapshotでruntime失敗を確認する

- 証拠: verification/t6-mutations.json。R1 LOC現在上限、role/nullable/stride/累積offset、metadata pointer aliasと親境界、nested重複/補助CP基点、CCSID alias/bitdata/XML/array、full frame/expanded/metadataのcurrent上限、native header課金、入力2pass/片pass/UTF8出力work、未知型のscalar誤変換の24件すべてがruntime test failureとなった。全5sourceのbyte一致復元も確認した
- 決定: 初稿で生存したwork mutantを最終へ補完せず、oracle強化後snapshotで24件を最初から実行した。compile失敗は検出成功へ数えていない
- 影響: 独立R2と復元後の両OS最終行列を別に確認する。これはpure metadata回帰の証拠であり、Source準拠・native実機・GUI・全移行の受入を代替しない


## D40: T6の両OS最終行列と独立R2を確定してlocal commitへ進む

- 証拠: verification/t6-{linux,windows,mutations}.json。Linux/WindowsのSQL lib＋全database/numeric_allocation13binaryはdefault154/client193、Node無し各193、全doc38、client examples/all-targets Clippy、fmt成功。失敗・ignore0。R1 must1/should1の修正後、R2は0件。24意味変異はruntime失敗と全source復元を確認した
- 決定: T6だけを完了とし、strict/明示stage/秘密scan/local commit/cleanを経てT7へ続く。初稿lint、R1前の153/192行列、生存したwork変異、Source helper bitmap不足の各receiptを最終結果へ混ぜない
- 影響: これはpure SQL metadataの限定scopeで、全hostserver/workspace・native SQL実接続・GUIの合格ではない。親F52/F53のSource pure/live、03のCALL設定判定、正式子test/review/crossと親統合を別に残す。coding終了時unplanned_lookups=3、T3 D17/T4 D22の正式60独立確認も維持する


## D41: T7は有界row ownerとprivate LOCを分け、累積row予算を既存executionへ課金する

- 根拠: 親F54のactual全class/consumerとpure2fresh。T6を9dabfc6へlocal commitしclean確認後にT7へ進んだ。Windows input desktopはまだscreen_saverでGUI未完了を保持する
- 決定: RowBatchはfull envelopeを所有し、metadataから必要な固定layoutだけをsame-ledger有界copyする。名前/label/bodyはcopyしない。全CPのsigned header/indicator表/field spanを先検査し、empty/count0/unknown tail/EOF同梱行を保持する。~~rowstrideを常にphysical width以上にする~~はD43で実row有りの場合へ限定した。実rowのpaddingを許し、未実証のtoken/stride/family等値制約を加えない
- 所有と予算: 各row/container/実capacity/header/raw/typed/privateLOCを課金、LOCの4byteとhint/maxをremote能力と混同しない。OperationWorkにcrate-private rows proxyを足して既存ExecutionWork.rowsへ一度だけforwardし、全構造検査後・row allocation前に全declared rowsを累積課金する。後の失敗でもrefundしない
- role: Columns/Markersを明示し、SqlCellの既存public decodeはColumnsのまま、最小crate-private共有kernelへColumns/Markersだけを渡せる形にする。~~marker-role LOCを一律Unsupportedとする~~判断はD51でoutput/inout/未知方向だけへ限定した。inputbindingのLOCと結果台帳へ繋がるLOCを混ぜない。後のCALL consumerへ固定output rowの実機対応を測定済みとは伝えない
- 影響: scopeはrow本体/必要時配下・database_row test・mod、limits.rs proxyとcell.rsのrole別kernel最小同期に限定する。アンカー内の既存所有元確認で想定外探索合計は3のまま。Source/OS/Cargo/fmt/変異/承認/commitはroot、authorは内部実装だけを直列実行する


## D42: T7のSource固定row実機観測とnative consumerの受入を分ける

- 根拠: 親F55の2freshはSourceの2row/2column/indicator stride2/row stride8、NULL−1と通常0、各非NULL値と明示close/delete ackを確認した。今回fetchはclass0/RC0であり、F19の別条件のEOF同梱行へ統合しない
- 決定: nativeはheader statusとrowsを独立保持し、既知EOFも未知statusもデータを破棄しない。public borrowed metadataの固定layoutを新batch ledgerへ課金copyできるが、remote会話/markeroutput対応/LOC能力の認定は03/04へ残す
- 影響: 通常testへACS/Java/実機を要求せず独立syntheticで再現し、Windows screen_saverとnative接続/正式統合未完了を保持する


## D43: T7のcount0 headerへ実row用のmetadata整合条件を押し付けない

- 根拠: 親F54補足。rootが追加でactual JDServerRowCache.fetchを読み、Sourceはcount0時にfield spanを参照しないことを確認した。Original/Extendedのcount0/column0/stride0 full headerも独立pure2freshで受理された。初期D41の「列数一致/幅がstride内」は実row有りの場合に限定する
- 決定: count0はmetadataが非emptyでも全0の正しいfull headerを保持し、列数/span一致はcount>0だけに適用する。negative count/dimensions、declared columnのrole cap、RowBytes cap、header/CP境界は空でも検査する。空CP/不在との区別を維持する
- 影響: 実装前のroot照合としてauthorへliteral回帰caseを依頼した。空block consumerの追加探索を1件数え、coding終了時unplanned_lookupsは合計4（D33の3＋今回1）にする。tasksの原典アンカーへJDServerRowCache/F18を補う。実機空block形状やnative会話の合格は主張しない

D43補足: count0ではindicator entry自体が無いため、step1も保持する（Source最終pure2freshで確認）。step1のInvalidLengthはcount>0へ限定する。emptyで全0へ正規化せず、nonnegative宣言値/unknown headerを残す。


## D44: T7 consumerが見つけた共有envelope上限の再検査漏れを所有元で揃える

- 根拠: authorの実装前内部照合で、ReplyEnvelope::check_current_limitsはphysical/expanded長だけを見て元CP index actualcapacityを照合せず、未知CP多数の旧ownerを小さいLogicalCodepoints policyへ渡せた。rootも実コードを確認した。さらにRawRegion::from_ownedの初回admissionはpayload actualcapacityをbyte capへ含めるが、旧rawを新policyへ渡したparse/consumer/format snapshotはlenだけを見ており、初回と基準が一致しなかった
- 決定: RawRegionのfull backing actualcapacityをcrate-privateに照会し、Envelope初回parseとcurrent再検査は同じactualcapacityをphysical/expanded capへ照合する。Envelope再検査はCP index actualcapacityも照合する。formatのdirect DescriptorSetチェックもfull backingとCP index snapshotを照合し、envelopeを経ないmetadata consumerの抜けを作らない。public mutable/extraction/Cloneや本文再parseは追加しない
- 検証: oversized owned Vec rawの旧policy→len内だがactualcapacity未満の新Frame capを、初回Envelope parse/currentRow/metadata directsetの各入口で拒否する。未知CPを含む全indexの小さいcurrent LogicalCodepoints capも検証し、DATA-only block countで代替しない。既存SQL全suiteで対になるconsumerの挙動を確認する
- 影響: scopeへwire.rsの共有admission/currentcheck/indexcapacity照会、cell.rsのprivate backingcapacity、format.rsのsnapshot最小同期を加える。共有ownerと既存consumer結線の追加探索を1件数え、coding終了時unplanned_lookupsは合計5（D43の4＋今回1）。R1前の通常実装確認であり、独立点検のfindingsへ加算しない。原典やlive事実の変更ではない


## D45: T7の公開column契約とDATA stride上限の負境界を反証できるoracleへ補う

- 事実: R1は0件、Linux/WindowsのSQL187/226/doc40とNode無し226は成功した。しかしrootがpublic SqlCell::decodeの固定ColumnsをMarkersへ変えた場合と、DATA headerの初回RowBytes stride照合を除いた場合の2変異は、既存value/row/lib試験で生存した。元の製品codeの判定自体は正しく、all source復元を確認してinitial receiptへ残した
- 決定: public decodeはColumns1/Markers2でcolumn1を拒否し、逆のColumns2/Markers1で同columnを受理する差分policyを検証する。DATAはmetadata width/stride4が許容されるRowBytes4のpolicyで、実DATA stride4成功/5拒否を両familyで検査する。metadata側のstride capや正境界だけでDATA固有の負境界を代替しない
- 影響: authorへ同test内の最小追加を依頼し、製品codeは変更しない。rootの追加観点をR1 findingsへ混ぜず、修正後snapshotの最終意味変異とR2でテストの反証力を確認する。初稿成功を最終件数へ補完しない


## D46: T7のEOF付き行は値だけでなくbatchの行数でも反証する

- 事実: 強化後のroot最終変異候補は、公開column契約・DATA stride負境界・完全header後のbody欠落・累積rowsの順序等14件がruntime失敗したが、EOF/closed時だけRowBatch::row_countを0へ変える15番目は生存した。EOF試験はrow0の値を検査したが、件数accessorを照合していなかった。全sourceを完全復元してinitial receiptへ保持した
- 決定: EOF/closed/More/Unclassifiedの各ケースでbatch row_count1とblockの宣言row_count1を明示し、RLE EOFにもrow_count1を追加する。取得済み値が読めることだけで、consumerが使う件数の不正を反証したとしない
- 影響: authorへ同testのassertionだけを依頼し製品codeは変更しない。R1 findings0へ混ぜず、修正後snapshotで全候補を最初から実行し、復元後の通常行列とR2を別に確認する


## D47: T7の最終30意味変異は強化後の同じsnapshotですべてruntime失敗する

- 証拠: verification/t7-mutations.json。公開Column/Marker差分、初回DATA stride cap、完全header後body範囲の事前検査、累積rowsの課金/順序、DATA family/指標全表/行と指標offset、count0条件/宣言columncap、不要なtoken/stride一致、EOF件数、LOC bits/NULL/MAP/markerUnsupported、current typedUTF8、native header課金、RLE logical、full actual backing/CP indexとdirect metadata snapshot、signed negativeの30候補がすべてruntime test failure。5sourceのbyte一致完全復元を確認した
- 決定: 初稿で生存した2oracleとEOF getter変異は別receiptに保持し、テスト強化後に原版のtargeted5binary107件成功を確認してから30件を最初から実行した。compile失敗を検出成功へ数えず、復元後の通常行列/R2も別に確認する
- 影響: 意味変異は内部pure回帰の証拠で、Source/実機/GUI/全移行の受入へ広げない。R1 findings0、unplanned_lookups合計5、正式60のT3/T4引継ぎを維持する


## D48: T7の最終両OS行列と独立R2を確定しlocal commit後T8へ進む

- 証拠: verification/t7-{linux,windows,mutations}.json。SQL lib＋全database/numeric_allocation14binaryでLinux/Windows各default189/client228、Node無し各228、全doc40、client examples/all-targets Clippy、fmt成功。失敗・ignore0。独立R1/R2はともに0件、30意味変異はruntime失敗と5source完全復元を確認した
- 決定: T7だけを完了としてstrict/明示stage/秘密scan/local commit/clean後T8へ続く。初稿187/226行列と生存oracle/EOF mutantのreceiptを最終結果へ混ぜない。公開Column契約・全DATA body事前検査・累積rows・EOF件数・privateLOCとshared actualcapacity/index再検査をnative pure契約として維持する
- 限定: expanded producerのallocator余剰capacityを強制する新unsafe/observerは作らず、actualcapacityの共有checkと通常RLEのcurrent Expanded capを検査した。物理RSS、全package/workspace・native SQL会話・CALL output実機・GUIを合格としない。full child test/review/crossと親統合、T3 D17/T4 D22の正式60独立確認を残し、coding終了時unplanned_lookups合計5を記録する


## D49: T8は全fieldの検査とemit予算を先に確定し、共有scalar kernelで原子的に書く

- 根拠: 既存ValueDescriptor::encode_intoは1field単位で検証/課金/出力するため、複数fieldをそのまま順に呼ぶと後続失敗でcaller出力が部分変更される。T3 MarkerRowはpayload全体をRowBytesへ課金し、T7のphysical row strideの定義とも一致しない
- 決定: paid BindingPlanは固定layoutと検証済みscalar emit planを持ち、SqlValueだけをimmutable borrowする。元metadata/name/rawは保持しない。value.rsにsealed plan/emit-work/入場済みinfallible emitを置いて既存public単一encodeと共有し、全field/current caps/全work/両out容量を検査後にrow/descriptor/pairを変更する。hidden全row staging/codec複製を作らない
- request結線: typed MarkerRowはphysical strideとbodyを分け、RowBytesはstride、FrameBytesはpayloadへ適用し、request作成/再countでも同じ値を再検査する。output期待bitは元方向から決め、出力予約だけで本文のNULL/default/unassignedへ変換しない。新しいpublic raw producerやNode互換は作らない
- 影響: scopeはbinding本体/必要配下・database_binding test・mod、value.rs共有kernel、request.rs typed seam/対応private test。current inputのlogical/actual capacityも検査し、普通の入力NULL ownerはBinding::Nullへ正規化する。公開NULLは元nullableへ従う

## D50: T8のfresh descriptorと出力専用予約はF56/F57の確認済み表へ従う

- 根拠: Source pure2freshの完全literal packet比較と27scalar getter/default byte比較、actual high-level制御の直読
- 決定: Original/Extendedだけを明示選択しtoken1、fresh fields/name/予約部を0へ初期化、Sourceのnative class|1とcanonical precision/scale、元CCSIDを使う。元方向をfreshの0で上書きした扱いにしない。Original signed寸法の範囲外は拒否し、super/variable/arrayを黙って送らない。rowは1、指標幅2。Value/Null/default/unassigned/out reservationの状態と方向を先に検査する
- 出力予約: F1は専用stubでindicator0。F57のzero/bool/packed/zoned/ISO date-time初期patternを使い、通常Date/Timeの値やNULLへ変換しない。timestampのstub fractionは指定p、codec変換は構築時に有界scratchへ事前実行しemit中に失敗しない。未知scalarの予約patternは推測せずUnsupported
- 入力LOC: 非NULL F0だけをcrate-private wire atomで受け、public整数/binaryをhandleへ変換しない。F0のNull/default/unassignedはhandle不要の明示指標と0slotとして扱える。F1/F2/未知方向LOCとbad widthはUnsupported。元max hintは精度のwire bitsへ用いるだけで全量allocationへしない。原典Original max欠落は−1
- 影響: Source canonical getterの追加探索1件でunplanned_lookups合計6。input/state byteのpure成功をnative host CALL/LOB会話成功へ読み替えず、03/04/06のregistry/寿命/実機検証を別に残す

## D51: T8結線で判明したLOC bit-dataとinput echoの過去制限を訂正する

- 根拠: 親F57のactual SQLDataFactoryは964/CCSID65535をBlobLocatorへ分類し、fixed parameter resultは入力fieldも含む元layoutへ設定する
- 破棄: D41/T7の「marker-role LOCを一律Unsupported」は広すぎたため、~~すべてのmarker LOCを拒否する~~を撤回し、output/inout/未知方向のLOC拒否へ限定する。F0 input echoにはremote authorityを付けない。T6の964/65535をClobとする事実主張も撤回する
- 決定: format/mapping.rsのprivate LOC kindをCCSID bit-dataに合わせ、row.rsのmarker LOC gateを元方向で分ける。new binding testでraw/native type維持＋Blob kind、F0 LOC/F1 scalar混在echo許可とF1/F2/未知方向拒否を確認する。Slot width4検査と公開token無しは維持する
- 影響: T8 scopeにformat/mapping.rs・row.rsと最小対応testを追加する。全metadataをinput値へ変換したり、Input echoからresult tokenを作るcompat経路は追加しない


## D52: T8のSource marker実機観測とnative pure受入を分離する

- 根拠: 親F58、verification/source-binding-live.json。Source preparedの整数/NULL/UTF8が1row完全一致、fresh Extended descriptorとparameter row指標/長さ/codec/prefixが2fresh一致し、後続constant query/local closeも成功した
- 決定: F56の低位complete literal packet比較、F57のpristine scalar getter/default byte、F58の高位実機入力markerを別条件の証拠として持つ。nativeは独立syntheticで対応し、output marker/CALL/inputLOC会話の未確認を埋めない
- 影響: high-level cleanupをremote ackへ拡大せず、source純粋出力予約を正常Date値へ転用しない。03/04/06と親統合のnative実機/GUIを維持し、unplanned_lookups合計6は変更しない


## D53: T8のDEFAULT/UNASSIGNED実機証拠は条件と失敗を分けて保持する

- 背景: 親F59の初回Source実機はstage4で失敗しremote_unknown=true。詳細分類の無いまま別条件の新規2freshへ進んだ点は、通信不明時に次freshへ進まないdesignの安全方針に照らして不十分だった
- 決定: 初回失敗receiptと別条件の成功receiptを分離して保存する。初回原因/remote資源の状態は未確認、後続成功による解消扱いや別job cleanupはしない。追加実機試行を止め、native pure実装/内部検証を進める
- 理由 / 代替案: 同job専有表の別条件2freshでは値・−5/−7指標・slot0・DROP ack/不存在を確認できたが、初回との因果は確定していない。UNASSIGNEDの全SQL文脈での成功やnative会話の合格へ一般化しない
- 影響: bindingは指標を正確にencodeし、SQL文の適用可能性を推測して補正しない。03/06のlive計画では失敗段階/既知replyと通信不明を区別し、unknownのまま次freshへ進めない。unplanned_lookups合計6は不変


## D54: T8の独立点検前に課金headerと初回compile/lintの問題を修正する

- 背景: author凍結前のroot静的点検で、descriptor fill後のheader書込みが0marker時に未課金だった。初回Linuxのexample buildは成功したがtestでfixture helperとローカルmetadata変数が衝突し、修正後default214/client253成功、Clippyで予約fixture tupleのtype_complexityが出た
- 決定: emit課金はdescriptor fill＋header実write8/12＋field実write12/14×N、row fill＋header実write14/16＋指標＋scalar emitへ揃える。0marker両family/2integer pairの独立247work oracleで上限直前と原子性を検査する。test helperをmetadata_fixtureへ改名し、tupleは意味を示す型aliasにする
- 理由 / 代替案: 0markerにもheaderがありcount比例の余裕では補えない。compile失敗やlint失敗はruntime反証/最終成功へ数えず、独立点検前の通常修正として残す
- 影響: 製品の公開契約/原典事実は変更しない。author凍結後のroot fmt/初回行列を終えてからT8 R1へ渡し、後続の反証は完全復元後の同じsnapshotで確認する


## D55: T8 R1の行幅上限oracleを単一値の上限から分離する

- 背景: 独立点検R1はshould1件。既存のstride4/max_value4・現在RowBytes3/ValueBytes3では、行幅検査の削除を別のValueBytes検査が隠していた
- 決定: private requestの既存caseを2marker/stride8/max_value4・RowBytes4/ValueBytes4へ変更する。BindingPlanにも2integerの同じ負境界を両familyで追加し、count拒否とpair出力不変を検査する
- 理由 / 代替案: 同時に複数のcapを越す入力は検査の独立性を証明しない。製品条件は変更せずoracleだけを補強し、意味変異で行幅guard自体の必要性を確認する
- 影響: R1は修正前にCLIへfindings1を記録済み。反証と復元後通常検証の後、同じsnapshotを上限内のR2へ渡す


## D56: T8の24意味変異は同じ修正後snapshotでruntime失敗と完全復元を確認する

- 背景: R1の独立行幅oracleを補強した後、通常targeted4binの92件が成功した。初回反証のheader課金除去は変異コードの整数型推論が曖昧でcompile失敗し、runtime反証とは数えなかった
- 決定: 初回receiptを別保持し、その変異表現を型推論可能な同値の減算へ直して、全24件を修正後snapshotから1件ずつ適用/実行/復元した。全件でruntime test failureを確認し、全対象bytesを完全復元した
- 理由 / 代替案: descriptor token/header課金、scalar/row/pair予算と原子性、NULL/default/unassigned/output/nullable、private LOC identity/bit-data/input echo、実capacity/paid header、pristine pattern/canonical precision、request出力bit/stride-vs-bodyとcurrent capを別々に反証する。compile/lint失敗や未実施を合格へ混ぜない
- 影響: verification/t8-mutations.jsonの24件とinitialを分離し、R2へ渡す。通常の最終Linux/Windows/Node無し行列は復元後のsourceだけで再実行する。live/全workspace/GUIの成功は主張しない


## D57: T8最終両OS行列とR2を確定しlocal commit後T9へ進む

- 背景: R1 should1の独立行幅oracleを修正し、R2はok/findings0。復元後Linuxとnative Windows MSVCでSQL対象default215/client254、doc44、Node無しPATHのcompiled15bin/client254が成功した
- 決定: verification/t8-linux.json・t8-windows.jsonと24意味変異/初回非合格receiptを分離して確定する。両OS client examples build/all-targets Clippyとfmt checkも0。T8をcheckしてstrict/明示stage/秘密scan/local Conventional Commit/clean確認後、T9へ直ちに進む
- 理由 / 代替案: D27どおりSQL全suiteのtask検証であり、full package/workspace/実機native SQL/GUIの合格へ拡大しない。Source条件付き成功と初回不明状態はF59/D53のまま維持する
- 影響: R2後のroot最終出典点検で新規2moduleの冒頭にactual class/method参照だけを追記した。実装/test semanticsは不変で、追加コメントも正式60 reviewの対象に含める。R3/上限変更は行わない。codingのunplanned_lookupsは合計6、T9とcross/正式test/reviewは未完了


## D58: T9は単位付きpure LOBと明示的なpaid write chunkを用い、remote能力を作らない

- 背景: 親F60の原典直読/pure2freshでrequestとreplyのprefix/単位が確定した。write CP381dはFFFF+i32 byte長+bodyであり、borrowed bodyだけでは共通RequestPlanへ連続payloadを渡せない
- 決定: 新規lob.rs/必要配下・tests/database_lob.rs/mod.rsで実装する。unitはBytes/~~Utf16CodeUnits~~ GraphicUnitsを明示（親designの2byte wire単位であり、UTF16とは断定しない）し、位置/長さのunit一致・checked byte換算・signed32 wire範囲・ChunkBytesと現在capを検査する。offset+countはcheckedに計算するが、Sourceに無いsigned32 end上限やhost maximum推測を追加しない
- 所有: public WriteChunkはprefix6+bodyを同じpaid zeroizing RawRegionへ一度だけcopyし、native owner/header/実capacity/workも課金する。unit2は偶数bodyを要求するが文字decode/stream境界は04へ渡す。後のOwnedRequestと同時保持中は両方を課金する。caller-buffer count/emitはこのchunkをborrowし新たなjoin bufferを作らない
- 能力: request factory/target/locator handle borrowはcrate-private。03/04が同Database/statement/result/slot/世代を検査後にだけ渡す。32bit handleの符号を潰さず、新規public整数→LOC/remote tokenやoutput writeを追加しない。wire column CPはoptional role+0-based ordinalをchecked+1、current Columns/Markersとsigned32を確認する
- 返信: LobReplyは同envelope ledgerでpaid indexを持ち、順序/重複/unknown CPを保つ。CP380fのemptyと通常data、opaque prefix2/declared units/body/tail、CP3810のselector0/4/8・unknownを区別し、既知負長/short/overflowを拒否する。length0/absence/empty DATAを潰さず、class/RCを成功/free ackへ変換しない。public recordはborrowed/redacted、名前/SQL/raw本文を暗黙表示しない
- 影響: chunk capはscalar capやwhole envelope capと混ぜない。全known data構造を先に検査し、保持backing/CP index/実capacity/current policyを再検査する。RLE logical bodyを再展開せずold/VLFは既存拒否を維持する。full package/workspace/GUI/native liveは正式test/親へ残す。原典prefix追加探索1件でunplanned_lookups合計7

D58命名訂正: rootがauthorへ渡した初稿のUtf16CodeUnitsという呼称は、親designのGraphicUnitsと一致せず、2byte変換から文字codecを断定するため撤回した。実装開始直後にauthorへ訂正を通知し、wire unitはGraphicUnits、04の入力対応はUTF16 DBCLOB限定という別の境界を維持する。追加の原典探索や仕様変更ではなく既存親designとの照合であり、unplanned_lookups合計7は不変。


## D59: T9の独立点検前にread予算と未使用columnを分離し、課金oracleを独立化する

- 背景: rootのauthor中静的点検でReadのrequested byte換算/ChunkBytes再検査不足と、Write/Freeでも未使用のcolumn capを課していたことを確認した。author凍結前に補正し、offset=i32max/count1の範囲終端とcurrent read/write/columnの負境界を追加した
- 決定: column CPを送るLength/Readだけにchecked+1/current role capを適用し、Readはunit→byte換算したrequested countを構築/再count/emitでChunkBytesへ検査する。whole current lengthのi64max保持には要求i32/ChunkBytesを課さない
- 検証: 初回Linuxdefault227/client266は成功、Clippyのmanual_is_multiple_ofを同値の標準methodへ修正した。rootはowner/index headerのsize+実capacity+entry feeを独立計算し、失敗時retentionの完全復元と、50byte free requestの4pass+bounded builder workを固定値から検査する
- 影響: 追加observer/unsafe/shared owner変更は不要。compile/lint/初稿成功と最終反証後成功を分け、同じsnapshotの通常行列と独立R1へ進む。unplanned_lookups合計7は不変

D59事前oracle補足: rootが追加した最初のfree request期待cost280には、authorが既に課金していた7slot scratch168が含まれておらず、実測448と一致しなかった。verification/t9-precheck-initial.jsonに非合格として残し、native builder size+7slot size+独立50byte frameの4passという期待式へ直した。製品を期待値へ弱めず、0/1相対差だけに依存しない検査とする。column/markerのrole負境界にも、Columnsだけ小さいpolicyでMarkersの同ordinalを許す正境界を補った。


## D60: T9 R1の初回DATA上限を独立化し、RLE logical bodyの結線も反証する

- 背景: 独立R1はshould1件。現在capの再検査はあっても、初回LobReply.parse時のChunkBytes guard削除を捉える負境界が無かった。CLIへfindings1を修正前に記録した
- 決定: GraphicUnitsの宣言2/実body4byteをChunkBytes3で拒否、4で受理する。ValueBytes/FrameBytesは十分大きく保ち、失敗時ledger完全復元も比較する。rootは別にT5 RLE wrapper→logical CP380f/3810→LOBのpositive fixtureと、保持expanded bytesの現在上限を加える
- 理由 / 代替案: 入場時と再利用時のcapを同じテストとして扱わない。RLEでphysical compression bitが残っていてもlogical bodyを使用し、局所LOB再展開や一律拒否へ戻らないことを確認する
- 影響: 製品変更無しでoracleを補い、意味変異/復元後通常検証/R2へ進む。Source primary/live/workspace/GUIの成功へ拡大せず、unplanned_lookups合計7は不変

D60 fixture補足: rootの追加RLE caseはnormal decode自体は成功したが、低ExpandedBytesのtest policyがRowBytes/ValueBytesとの既存相互関係を満たさず、policy構築でInvalidInputとなった。初回記録へ分離し、helperがExpandedBytesと従属上限を揃える形に訂正した。DATA4byteを十分許す従属値なので、expanded backing上限の独立負境界は維持する。製品の上限規則は変更しない。


## D61: T9の26意味変異は修正後snapshotでruntime失敗と完全復元を確認する

- 背景: R1の初回DATA cap負境界とrootのRLE positive pathを補い、通常targeted2bin40件が成功した。初稿のlint/独立oracle不足/追加test policyの非合格はt9-precheck-initialへ別記録済み
- 決定: verification/t9-mutations.jsonの全26件を同じsnapshotへ1件ずつ適用/実行/復元し、全件runtime test failureを確認した。sourceは元bytesへ完全復元した。compile/lint失敗や未実施をruntime反証へ混ぜていない
- 理由 / 代替案: unit/FFFF prefix/byte長/方向付きcolumn/bitmaps/truncate/単位換算/空DATA/負長/未知selector/total-vs-chunk/初回と現在cap/native headers/scratch work/RLE logical/offset clampを別々に反証する。guardがあることだけの走査ではテストの検出力を示せない
- 影響: 復元後通常行列とR2へ進む。新規Source/live/workspace/GUIを測った証拠ではない。unplanned_lookups合計7は不変


## D62: T9最終両OS行列とR2を確定しlocal commit後crossへ進む

- 背景: R1 should1を修正しR2はok/findings0。反証復元後Linux/native Windows MSVCでSQL対象default230/client269、各16bin、doc49、Node無しPATH client269/16binが成功した
- 決定: t9-linux/t9-windows/t9-mutations26件とprecheck-initial、親Source pure2fresh/初回期待値不足の証拠を分離確定する。両OS client examples build/all-targets Clippy、fmt checkも0。T9をcheckしstrict/明示stage/秘密scan/local Conventional Commit/clean後、全9taskのcrossへ直ちに進む
- 理由 / 代替案: このtaskはpure wire/所有/予算の契約検証。native SQL接続/remoteLOC能力/host freeやtransactionの完了、stream文字decode、全workspace/GUIの合格へ広げない。F59の初回remote unknownは残る
- 影響: 実装/test semanticsのR2後変更無し。cross/正式test/reviewは未完了でcoding承認もしない。codingのunplanned_lookups合計7。03/04/06と親統合へ未確認範囲を引き継ぐ


## D63: crossで発見した共有viewの現在backing上限を所有元の共通核で修正する

- 背景: cross R1はmust1。T1 retain_parameter→record_sliceがview長だけを検査し、T7 D44のactual backing再検査を迂回できた。公開scalar sliceも同じ保持構造なので対にして点検した。CLIへfindings1を修正前に記録した
- 決定: RawRegionのsealed checked_view_rangeへchecked range・backing kindの実capacity・scalar/record固有のview長capを集約し、slice/record_sliceの両方から呼ぶ。新owner fee/Arc clone前に拒否し、失敗でretentionを増やさない。recordをscalar ValueBytesへ誤分類しない
- 検証: 96byte frame/50byte CPと実capacity256を旧policyで受理し、現在cap64/128でretain拒否・実capacityのcapで受理する。Frame/Expanded別に検査し、CP50がValueBytes2でもnon-scalarとして受理されることを確認する。公開sliceはFrame/Expanded/Rowのspare256/論理16に現在cap32、length0/2で拒否、cap256で受理、scalar length3はValueBytes2で拒否する
- 影響: 変更はcell.rsの共有view核とdatabase_wire/database_valuesの2回帰、工程記録だけ。元ledger/zeroize/byte範囲/typed値規則は維持する。原典/実機の判断ではなくnative所有契約の修正で、unplanned_lookups合計7は不変。反証・両OS検証・cross R2/strict/local補正commit後にcoding承認/正式testへ進む


## D64: cross補正の6反証を確定し、復元後R2と両OSを再確認する

- 背景: shared view補正後のLinux SQL対象default232/client271/doc49、client examples/all-targets Clippyが成功した。新規回帰2件はFrame/Expanded/Row・logical長と実capacity・scalarとrecordの別capを検証する
- 決定: 実capacity guard削除、capacity→logical len、全kindをFrame capへ誤分類、scalar cap緩和、recordへscalar cap誤適用、empty view迂回の6意味変異を1件ずつ実行し、全件runtime failureと元bytesへの完全復元を確認した
- 理由 / 代替案: 一方だけを直すと対になるview経路から保持上限を迂回できる。共通核の必要性と、scalar/non-scalarの区別をそれぞれ独立に反証する
- 影響: verification/crossfix-mutations.jsonを保存し、cross R2/復元後両OS行列へ進む。Source/liveや全workspace/GUIの合格ではない。unplanned_lookups合計7は不変


## D65: cross補正の最終両OS検証を確定し、補正commit後に正式testへ進む

- 背景: cross R1 must1をD63で修正し、R2はok/findings0。復元後Linux/native Windows MSVCでSQL対象default232/client271/doc49、Node無しPATH client271/16binが成功した。client examples/all-targets Clippy/fmt checkも0
- 決定: crossfix-linux/crossfix-windows/crossfix-mutations6件を確定し、strict/明示stage/秘密scan/local補正Conventional Commit/cleanを確認する。その後coding tasks_done9/unplanned_lookups7をCLI承認し、直ちに正式testのguard/startを行う
- 理由 / 代替案: crossを通常タスクの点検件数へ混ぜず、正式test/reviewの代替にも数えない。補正はnative viewの保持/上限契約だけであり、実機/全workspace/GUIの合格へ拡大しない
- 影響: 9taskをまたぐ共通核の欠落を別commitとして残す。cross R2後の実装/test semantics変更無し。formal testでfull workspace/default/client・必要examples・Node無し・smokeを確認し、formal60ではD17/D22/D57の保留観点も含める


## D66: 子02の正式testを両OS workspace/Node無し/起動へ広げ、親の未確認を分離する

- 背景: 全9taskとcross補正をlocal commitしcoding承認後、guard test/event startを通して正式検証した。Linux workspace default971/client1121、Windows970/1120、両doc49、両Node無しhostserver client683/61binが成功した
- 決定: full packageを含むworkspace all-targetsの両featureと必要build/examples/Clippy/fmt、既存5smokeを正式証拠へまとめる。5smokeは専用Linux Xvfbでexit0、Python合成21・SCS4case/85stepも成功。caseメトリクスpassed5646と、build/smoke command成功を混ぜない
- 理由 / 代替案: Windowsとの差1件は既存#[cfg(unix)]のsymlink/special-file caseだけ。LF/CRLF正規化した名前比較で確認し、ignored0を全OS同一surfaceの意味へ拡大しない。smokeはCLI仕様で親metricsへ記録されるため親変更も同じ検証commitへ含める
- 影響: 子02のpure担当範囲だけを承認し、native SQL会話/LOC台帳/stream/tx/cancel/実機/WindowsGUIの完了は03〜06/親へ残す。test-resultに未検証の穴を明記し、F59初回unknownも保持する。正式test失敗による差し戻し無し、次は正式60review。unplanned_lookups合計7は不変


## D67: 正式reviewの5観点を閉じ、確定コードのガイドを作って03へ進む

- 背景: test承認/検証commit a64ef26後にguard review/event start/coverageを実行した。family AC7/7・gap0/no_ac0。rootが要件/価値/規約と一次事実を、別contextが内部の正確性/保守性/規約をreadonlyで確認し未解消指摘0だった
- 決定: 正式ラウンド1のmust/should/nitを0/0/0と記録する。D17の82/80/80、D22の同値集合、D57のSource class参照を明示確認し、T3のR2当時18件とD17反映後最終20変異の時点も整理する。task/crossの件数は正式ラウンドへ混ぜない
- 理由 / 代替案: 大きい差分・責務横断・非自明な圧縮/所有/emitがあるため、skill60の3条件に従い確定コードのwalkthroughを作成した。child02だけで親のnative SQL・資源寿命・stream/tx/cancel・GUIが完成したとは扱わない
- 影響: 最終strict/明示stage/秘密scanとlocal review記録commit後、reviewをCLI承認して自動cursorの03へ従い、停止せず次のtasksへ進む。runtime/shared-envelope結線とtest-resultの穴を03〜06/親へ引き継ぐ。unplanned_lookups合計7、実装/test semanticsの正式test後変更無し

D67着地手順補足: review承認が更新するstate/metrics/currentと親activeSubtaskも同じ最終review commitへ含める。03のtasks内容には、そのlocal commit/clean確認後に着手する。CLIの自動cursor前進を手作業で巻き戻したり、新しい確認待ちを作ったりしない。

D67条項タグ補足: 承認CLIの未登録id警告を受け、convention statusでlocal登録0を確認した。移行元条項は参照checkoutの規約として適用しつつ、当repo未登録のidを効果集計へ混ぜないようreviewタグを[-]と本文の元条項名へ分離した。コメント出所の旧行も同じ整理とし、架空のlocal baselineや条項登録を作らない。指摘件数・コード・承認結果は不変。
