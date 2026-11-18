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
