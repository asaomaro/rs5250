# レビュー: statement client

## タスク点検ログ

### T1 R1

- [should] expanded/indexのcurrent cap反証が長さ/件数でも落ちるため実capacity検査の退行を捕捉しない — 根拠: `tests/database_shared_reply.rs` current cap試験。移行元条項`verify-by-mutation`。修正: private fixtureで有効なexpanded bytes/検証済みindexを有償で余剰capacityへ拡大し、長さ/件数が許容されてもshareが拒否される独立試験を追加 [conv:-]
- [should] 初回handle課金の期待値がgetter依存で0byte課金を捕捉しない — 根拠: `tests/database_wire.rs` envelope accounting試験。移行元条項`verify-by-mutation`。修正: 初回handleを`size_of::<ReplyEnvelope>() + ENTRY_BYTES`と直接比較 [conv:-]

正式reviewは未実施。taskcheckは前段の内部正確性/規約点検で、要件・価値・原典照合の代替ではない。

### T1 R2

CHECK: ok
FINDINGS: 0

rootの11意味変異は全てruntime assertion failureを確認して完全復元し、最終Linux/Windowsの通常行列も通過した。詳細は`verification/t1-*.json`と`test-result.md`。

### T2 R1

- [should] Database handoffのpeer/close_timeoutが既定値fixtureで固定値への退行を捕捉しない — 根拠: `client/connection.rs` handoff移譲試験。移行元条項`verify-by-mutation`。修正: documentation用合成IPv6識別子と750msのclose policyを保存metadataへ明示し、実loopbackの接続先/既定2秒とは異なる値の完全移譲を検査する。実接続peerの観測値を変えたという主張はしない [conv:-]

### T2 R2

CHECK: ok
FINDINGS: 0

rootの24意味変異は全てruntime assertion failureを確認して完全復元した。最終両OS行列も成功し、詳細は`verification/t2-*.json`とtest-resultのT2節へ記録した。T4で一時expectを除去する責務とRDBの未結線はD6に残す。

### T3 R1

- [must] admission/request/reply/metadataの単一operation budgetを合成できない — 根拠: `Registry::{charge,reserve_execution,reserve_result,set_columns,execution_work}`。修正前記録。D10を破棄してprivate所有境界を再設計中 [conv:-]
- [must] slot/親子探索が課金前に実行され、満杯Limit/重複Busyの拒否やresult探索で累積workを迂回する — 根拠: `Registry::{reserve_statement,free_id,reserve_execution,reserve_result}`。修正前記録。走査前admissionと拒否反復の反証を追加予定 [conv:-]

### T3 R2

CHECK: ok
FINDINGS: 0

R1のmust2はResources/Countersと封印RegistryOperationによる単一操作budget・全探索previsit課金へ修正した。rootがR2後にexact費用/stale可変操作/同scope第2frameのtest oracleを補強し、32意味変異は全てruntime失敗で捕捉・完全復元した。これらtest差分も正式cross/reviewで点検する。最終両OS行列も成功し、verification/t3-*.json / test-result / registry-handoffへ範囲と次consumerの責務を記録した。

### T4 R1

- [should] 正常/既知warningのclass/RCと複数SQLCA後方negative SQLCodeの矛盾をowned loopbackで反証する試験が無い — 根拠: client/database/exchange.rs::attribute_exchange / open_tests.rs::refusals_unknown_cps_and_missing_codec_close_without_finishing。対応: full SQLCA2件の後方negativeをclass/RC0/0と7/301双方で検査し、診断2件保持/Closed/次要求非送信を追加した（R1） [conv:-]
- [should] SQL固定header request ID/template length/min40の事前拒否を本文無しのpeerで検査していない — 根拠: client/connection.rs::Exchange::next_database_frame / open_tests.rs::all_four_physical_frames_share_one_operation_and_header_admission_precedes_body。対応: 3種の不正prefixをbody無しで送りUnexpectedReply/PossiblySent/peerEOFを追加した（R1） [conv:-]

初回通常Linux default540/client732は成功、Clippyは演算優先順位4とdrop_non_drop2で失敗した。authorへ最小修正を委譲し、Cargo/レビュー/変異の同時source変更を避ける。これら初回試験は最終snapshotの合格へ加算しない。

### T4 R2

CHECK: ok
FINDINGS: 0

修正後のunit115件は成功。Clippy指摘は乗算項の括弧とOperationWorkのlexical scopeで修正し、最終行列で再確認する。全長39のprefixは共通Headerを有効に保つためtemplate19と組み合わせる。template20のまま39なら共通Headerが先に拒否する。SQL固定形の各条件と全長条件が独立に到達可能だという主張はしない。

### T5 R1

- [must] NotSent証明が対象Registry/statement世代/今回のcreate試行に未結合で、同error参照から再発行・別Unknown資源へ適用できる — 根拠: client/database/exchange.rs::NotSentProof/ExchangeError::not_sent、registry.rs::statement_not_sent、D20。対応: D26で不要な復帰証明/復帰method自体を撤去。create_attempted後はNotSentでもUnknown/Closed非回収、元からReservedのpre-encode回収だけを維持した（R1） [conv:-]
- [should] 完全診断の検証後にtry_share又はset_preparedのwork/retentionで失敗すると取得済み診断を破棄する — 根拠: client/database/statement.rs::prepare、registry.rs::set_prepared。対応: move前admissionとprivate失敗owner返却、最後のdeadline/finish失敗のchecked takeを実装。診断付き合算work−1でLimit/Closed/診断保持を検査した（R1） [conv:-]

R1時点unit134件は成功。Clippyはcollapsible_if1とunused dead_code expect2で失敗し、点検中はsourceを変更せずreport後の修正へ含める。rootはtext移管actual spare capacity/独立寸法/currentwork exact fee、生成名ID7/9998の通常oracleを補強する方針で、これらをdelegated findingsへ加算しない。

### T5 R2

CHECK: ok
FINDINGS: 0

R2時点unit136件成功。残ったCounters.executionsの一時dead_codeをT6 consumerまでそのfieldだけに限定し、rootのtest-only補強後はunit137件/Clippyが成功した。追加試験は最終deadline expiry後のCreate/Prepare両stage診断復帰（実owned exchange・同絶対期限・peerEOF・Registryからtake・Database破棄後の保持）と、package拒否とは独立したunknown7ffe/row380eの全CP allowlist反証。公開producer/予算/製品振る舞いは変更せず、正式cross/reviewもこのtest差分を含めて見る。

rootの29意味変異は全てruntime assertion failureで捕捉して元source bytesへ完全復元した。内訳はtext移管の同allocation/domain/capacity/fee/work/寸法、版gate、名前/CCSID/markerbitmap、RLE、全CP/SQLCA/警告、重複marker、Reserved回収/Ready、admission診断保持/最後の2stage診断復帰、Unknown非回収、累積workである。compile failureを捕捉に数えていない。復元後の最終両OS行列は全て成功し、verification/t5-*.jsonとtest-result/registry-handoffへ記録した。

### T9 R1

- [should] Active guardのplain Drop/panic unwindをabandonと別に通常回帰へ追加し、Reserved/Unknown/Liveの資源・世代・actual counter・消費済work・恒久poisonを確認した（root実装、unit149/Clippy成功、22意味変異と最終両OSも成功） — 根拠: registry.rs::ReservedExecutionGuard::drop / D30 [conv:-]

### T9 R2

CHECK: ok
FINDINGS: 0

R2時点client unit149件/Clippy/fmt成功。R1のDrop回帰に加え、rootがguard/token/resource各retention admissionの1byte不足とexact費用・未bindを補強した。製品codeはR1から変えていない。rootの22意味変異は全てruntime失敗で捕捉・完全復元し、Linux/native Windowsの通常行列/Node無し/examples/Clippy/fmtを確認した。詳細はtest-resultとt9 receipt群。

### T6 R1・R2

各回 CHECK: ok / FINDINGS: 0。R1後のroot側の確認で、出力方向およびCP走査を同一操作の予算へ加え、CALLの初回結果応答にカーソル属性がある場合は反映する処理と既存回帰の検査を追加した。R2でこの差分を独立確認した。9変異と最終両OS行列はtest-resultに記録した。

### T7 R1

CHECK: ok
FINDINGS: 0

cursorの親子と実カウンターの返却、行確保前の合計上限、終端・診断、前カーソル回収と申告数の条件を確認した。

### T8 R1

- [should] CALLのclose_resultで先行カーソルはF2、最終カーソルはF0を実際の送信バイトで検査する。共有のwire assertionを追加し、F2をF0へ変える変異で失敗を確認した — 根拠: client/database/fetch_tests.rs::acknowledged_close [conv:-]

### T8 R2

CHECK: ok
FINDINGS: 0

先行CALLのF2、最終CALLとQueryのF0を実際の送信値で検査する補強を確認した。

### タスク横断点検 R1

CHECK: ok
FINDINGS: 0

子03の9タスクの結線について独立点検を実施しました。タスク横断点検の判定と正式reviewの指摘は別に記録します。

## ラウンド1（2026-11-18T13:34:30Z）

対象は `0f3b939..4750a41` の子03。coverageは親AC7件／design7件／tasks7件、未割当0件。純粋codec、認証済み接続の引き渡し、属性、SQL文、結果と明示解放の結線を確認しました。後続のLOB、transaction／取消、実機照合は各担当に残っています。

- [should] 属性とFull SQLCAを解析した後、追加走査の予算超過または最終deadline／finish失敗で診断の所有者を失う。予算超過の先行分岐は解析済みの返信をPossiblySentと分類する。prepare／execute／fetch／cleanupのように、取得済み診断をFailureへ移し、ReplyReceivedの状態と接続閉鎖を保持する。後段予算境界と最終期限切れを回帰で確認する — 根拠: crates/hostserver/src/client/database/exchange.rs:203、同:282 [conv:-]

独立読解とroot確認で同じ1件を確認しました。must 0、should 1、nit 0。codingに差し戻します。

### T10 R1 タスク点検

CHECK: ok
FINDINGS: 0

正式review R1から追加した診断保持の修正について、解析済み返信、予算境界・最終期限、ReplyReceived、接続閉鎖と既存の成功・拒否判定を独立点検しました。

### タスク横断点検 R2

CHECK: ok
FINDINGS: 0

修正後の属性、prepare、execute、fetch、cleanup間で、解析済み診断の所有、応答受領、期限、操作予算と接続閉鎖の契約を確認しました。

## ラウンド2（2026-11-18T13:53:54Z）

対象は `4750a41..cafdb0c`。R1の診断保持漏れはD36の修正と、3つの走査予算境界、絶対期限、返信受領と切断の回帰で解消しました。失敗時に解析済み診断を移す処理は、新たな返信解析・保持量の予約・ネットワーク処理を行わず、既存の属性成功／拒否判定と予算を維持します。

coverageは親AC7件、design7件、tasks7件、未割当0件です。修正と回帰のT10にもAC2／AC6が割り当てられています。子03の最終ソースでLinux・Windowsネイティブの行列、Node.js無しの実行とLinux起動を確認しました。実機SQL、WindowsのSCS入力フォーカス、04・05の機能は、それぞれ後続の検証に残ります。

独立点検は CHECK: ok / FINDINGS: 0。R2 must 0、should 0、nit 0。正式reviewの通算は must 0、should 1、nit 0で、未解消0件です。公開操作と所有境界の流れは [walkthrough.md](walkthrough.md) に、試験は [test-result.md](test-result.md) に記録しました。
