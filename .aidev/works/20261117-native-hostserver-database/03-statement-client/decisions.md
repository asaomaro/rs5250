# 判断記録: statement client

## D1: 子scopeと直列実装順序

親T3/architecture C5/C6を8 taskへ分解する。再split/新要件は無い。02正式review承認済み（259b189）を確認し、親T2チェックを同期した。共有返信のtyped consumer合成を先頭に置くのは02 walkthroughの申し送りをnetwork結線前に閉じるため。public Cloneで本文/索引/予算を暗黙複製する案と、各parserでrawを再parseする案は保持/work/RLE二重処理のため採らない。具体的な共有owner設計はT1の内部実装で確認する。

原典/実機/OS/検証/状態/コミットはroot専管。通常内部実装/点検だけを委譲し、各task commit/clean後に次へ進む。task全件後のcross/test/reviewも省略しない。03のunplanned_lookupsは0から数え、02の7件を引き継がない。現時点で追加の利用者判断は必要ない。

LOB操作/streamは04、transaction/取消は05、SQL probe/live/公開referenceは06と親統合で扱う。03単独の通常成功を実機/Windows GUI/親AC全体合格へ補完しない。親requirements AC4/AC7は兄弟scopeで、家族coverageが追跡する。

## D2: tasks独立点検R1のAC参照元を明示

should 1件を修正。子tasks内に親requirementsの正確な相対パスと完了条件節/AC1〜AC7を明示した。AC本文は複製しない。点検はtasks.mdだけの内部一貫性で、一次資料照合は委譲していない。

## D3: T1の共有返信は内部storageと明示的な有償handleに分ける

同じphysical/logical backing・validated CP index・headerをprivate `Arc<ReplyStorage>`に置き、storage/固定Arc control/index実capacityを同じ元ledgerで一度課金する。公開`ReplyEnvelope`にはhandleごとのleaseを持たせ、`try_share(work)`のcurrent physical/expanded/index capとwork/保持admissionが通った場合だけArcを共有する。Clone/Serializeは付けず、既存typed parserのconsume入口はこのhandleから同じ検査kernelを使う。本文copyやRLE再展開、CP再索引、共有時の別ledger作成は行わない。

これは検証済みnative返信の内部所有境界の変更で、プロトコル値/byte配置/ACS挙動を変える判断ではない。元ledgerの保持上限はその生成時に固定され、OperationWorkはledger identityを持たないため、新しいworkへの共有を「別ledgerへ移した」とみなす検査は作らない。01/02と同じ責務を維持する。通常コード/試験はauthorが作成し、rootが検証・変異・点検ゲートを担う。T1完了の主張は後の証拠を待つ。

## D4: T1 R1の2件は退行を捕捉する独立oracleで修正する

R1はshould 2件（current expanded/index capのcapacity→length退行、初回handle payload課金0の検出不足）。件数は修正前にCLIへ記録した。rootがprivate有償spare-capacity fixtureと初回handleの明示size oracleを追加し、関連通常試験は通過した。既存のpublic mixed plain/RLE試験も残す。本文/索引共有の実装は変更していない。source固定後の意味変異と最終両OS行列/R2は後のreceiptで記録する。

## D5: T1の検証・点検完了と次taskへの境界

最終snapshotでLinux/Windowsそれぞれhostserver全all-targets default538/client688、doc49、client全62binaryのcompiled Node無し688が成功し、examples build/Clippy/fmtも成功した。11件の意味変異は個別runtime失敗を確認し完全復元、R2指摘0件。receiptと範囲はtest-resultに記録。T1のunplanned_lookupsは0。parentのlive/GUI/statement consumerは未確認のまま。明示stage/秘密scan/strict/local commit/cleanの成功後にT2へ進む。

実行手順の注記: Windows node-free stageの完了確認前にrootがLinuxのread-only `cargo fmt --check`を1回実行した。sourceは変更していないが、stage内部のCargo終了との重複が無かったとは確定できないため、直列完了確認の手順からの逸脱として残す。Windows stageの明示完了後にfmt checkを再度直列で成功確認した。以後はfmt checkも全stage完了後だけに行う。

## D6: T2のcontext・SQL最小cap・options責務

rootが既存Client/bootstrap/Connection/Deadline、pure attributes/limits/errorと原典DBSQLAttributesDS/AS400JDBCConnectionImpl.setServerAttributesの該当setter/設定分岐を開き直した。T2は新規wire操作を送らず、ISO/precision63/extended/true-auto mode2という承認済みnative policyのtyped option境界だけを作る。原典のJava製品support bitmap/既定CCSIDのコピーやfallbackはしない。

同じsuccessful Client::prepareだけがcredentialsを持たないprivate Arc identityを共有し、bootstrapからConnectionへ引き継ぐ。public Clone/raw/context入口は足さない。Database handoffはwrong service・requested/effective SQL frame cap<40を消費/dropで拒否し、generic Commandの最小20byte規則を変えない。public Deadlineは非zero/最大1日を検査して既存absolute Deadlineを包み、取り出すたび期限を再生成しない。

optionsはcallerがCCSID/limits/isolationを明示し、auto_commit true・Extended・compression Noneを既定にする。decimalは63/63/0固定、変更builderは作らない。RDB入力はT4で既存strict owner/新ledgerへのadmissionと共に扱う。T2で別ledger由来SqlNameを受理する案は保持量の結線前なので採らない。現在pure属性にRDB setterが無いことをrootがrequest/attribute ownerを確認した追加探索1件として記録し、03のunplanned_lookups累計は1。T2で無条件にRDB対応済みとはしない。

T4まで未使用のcrate-private handoff/absolute deadline accessorだけに理由付きの狭い一時expectを許容し、実consumer追加時に外す。空のDatabase::openやraw escapeを一時利用者として作る案は採らない。公開SQL network操作のPhase追加はT4で対資産と共に行い、T2では語彙を増やさない。

## D7: T2の内部点検と反証oracle

R1 should1は移譲fixtureがpeer=localhost/close=既定2秒だったため固定値への退行を捕捉しない点。修正前に件数を記録し、rootが保存metadataだけを合成documentation IPv6/750msへ変更した。実loopback peer自体の観測値を偽装するのではなく、private handoffの保存asset完全移譲を測るfixtureである。CCSIDは37と1208の受理値を明示比較し、codec通過後に37へ固定される退行も捕捉する。T4用の一時expectの理由もparent/child/taskへ完全修飾した。

24件の意味変異は原本sourceを1件ずつ変更してruntime assertion failureを確認し、各回とfinallyで完全復元した。固定peer/close既定値、prepareのglobal identity/接続とhandoffでのidentity新造、service/effective cap/要求capの弱化、version/correlation破壊、codec fallback/CCSID固定、isolation/auto/format/compression/decimal/true-auto policy破壊、Deadlineのzero/過大/再生成を含む。R2指摘0。最終両OS/Node無しreceiptは後で記録する。

T2で追加探索が必要だったのはRDBの既存request/owner未対応と既存client_auth fixtureの再利用可否の2件。両者はroot/authorで同じ問いを確認したため重複加算せず、child03累計unplanned_lookupsは2（T1は0）。原典settersの再読は原典確認であって新たな未特定実装箇所探索とは数えない。

## D8: T2を検証・点検済みとしてローカル着地する

同一最終snapshotで両OSそれぞれdefault538/client696/pure doc49/client doc54、compiled Node無し696（62binary）、client examples/Clippy/fmtが成功。R2指摘0、24変異はruntime失敗を確認して復元済み。receipt/範囲はtest-resultとverificationに記録し、T2をチェックした。unplanned_lookups累計2。新SQL通信/実機/GUIの成功は主張しない。明示stage/秘密scan/strict/local commit/cleanの成功後、T3のRegistryへ続ける。
