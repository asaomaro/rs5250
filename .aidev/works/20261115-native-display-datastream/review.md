# レビュー記録

## タスク点検ログ
- T1 round1: 指摘なし。One/Two/Four shape・全span秘匿・検索/row/静的form・予算とpaired試験を独立点検
- T2 round1: 指摘なし。保持shape/creationの分離、有限な未解決progress参照、全caller/数値/予算を独立点検
- T3 round1: 指摘なし。private frame/constructor/query、count→emit、共有Budget、retained/working・owner/caller上限と秘匿を独立点検
- T4 round1: 指摘なし。WTD/SF/位置/属性、zero-WCCのIC/MC制御、noalloc共有GDS core、run境界、atomic費用とD13の限定例外を独立点検。点検開始後の作者最終0-sentinel補正を含む差分で確認
- T5 round1: [must] WCC2複合effectsがAlarm→MWoff→MWonで、原典MWoff→MWon→Alarmと逆。root一次資料確認F36を渡した独立点検がcontrol.rsを指摘。MWoff→MWon→Alarmへ修正し、直接assertと変異を追加。round2で解決を確認 [conv:-]

- [must][conv:agents!] T6 round1: datastream/field.rs:218 前方reuseのOnly/Pure初期化がincoming startへ向き、retained start82/end87でなくstart2を変える / 対応: 修正済（T6 round1）、F51で原典/二JVM確認
- [must][conv:agents!] T6 round1: datastream/write.rs:88/230 extNLS active ownerが無く、終了後のbegin消去とinactive SBA0/end拒否を誤る / 対応: 修正済（T6 round1）、F50の実測でactive/inactive差を確認
- [must][conv:agents!] T6 round1: datastream/control.rs:106 Either-activeを先頭SOで代用し、SI又は先頭上書き後の状態を失う / 対応: 修正済（T6 round1）、F50の独立boolと消去後の先頭保持を確認
- [must][conv:agents!] T6 round1: datastream/text.rs:301/314 emptyWDSFが最終SBA moduloを飛ばし、EA末尾後の正当な次文字を拒否する / 対応: 修正済（T6 round1）、F52の二経路で確認

- [must][conv:agents!] T6 round2: datastream/write.rs:242 WEA endがSBA=Sizeを末尾へ丸め受理する / 対応: 修正済、分岐前の上限検査を復帰。F53の2caseとatomic拒否試験、guard除去変異で検出し元byteへ復旧。max2到達のため第3回taskcheckは行わず、最終60 reviewへ変更を申し送る
- T6 round2: 前round1の4修正がowner/寿命/費用へ接続されたことをfresh contextが確認。4修正以外の確実な指摘は上記WEA境界1件だけ。rootの最終guard修正後は直接試験・変異・両OSで確認する

- [should][conv:-] T7 round1: saved.rs:382/D33 cross-config拒否の説明が生成元identity拒否まで含むように読めるが、実装はCCSID/復元先geometry上限のみ検査する / 対応: D36で契約を明確化、共通normal受理とunsupported alternate拒否の直接回帰を追加
- [nit][conv:comment-provenance!] T7 round1: frame.rs:101 inactiveは翻訳されないというcommentがD34/実装に反する / 対応: 公開投影せずactual dirtyでは翻訳するという説明へ修正

- [must][conv:-] T7 round2: apply.rs:282 WSF72 no-replyを5/7だけに限定してF55の正常4/8等を拒否する / 対応: 修正済、完全な長さ6以外はno-replyでREAD解除。4/5/7/8/20/255と既存READ待ちの直接回帰、旧分岐への変異で初回assert検出・byte復旧。max2到達のため第3回taskcheckは行わず、全workの60 reviewへ申し送る
- T7 round2: D36の共有normal受理/unsupported geometry拒否とinactive comment修正は整合を確認。最終query長さ修正はrootの直接試験・変異・両OS検証で扱う

## rootの一次資料・所有元点検
- T5: Cancelのread_pending flag解除と、空bodyのGDS6/7のprocessCommand文脈resetが不足していた。F36の原典に揃える。独立taskcheck round1の1件とは別のroot確認
- T5: Cancelの固定byte列生成を既存GDS builderへ揃え、D15の所有元を一つにする

- T5 round2: 指摘なし。WCC順序修正とroot補足のCancel/空GDS6・7/builder利用を含む最終差分で、rollback・所有・累積費用・固定診断を再点検

- [nit][conv:-] docs/reference/native-display-datastream.md のstdout無し保証を最終I/Oまで広げていた / 対応: schema/処理/上限失敗に限定し、最終write失敗の部分出力と受信側exit/JSON検査を明記（T8・ラウンド1）

T8ラウンド2: CHECK ok / FINDINGS 0。最終stdout失敗の保証範囲を訂正済み。Windows帳票GUIの環境競合は未合格・確認待ちとして保持し、T8チェック/commitと正式test/review/deliverはまだ実施しない。

T8 Windows帳票GUI追記: ユーザー操作停止後の元スクリプトが4cases/85steps・trustedInput/documentFocus/noNodePath=trueで成功。T8検証待ちを解消し、実装変更なしでタスクcommitと後続工程へ進む。先行2runの環境失敗はt8-validation.mdに保持する。


## 全task cross点検
CHECK ok / FINDINGS 0（round1）。共有ledger/projectionと継続partial、active/inactive dirty、欄入力範囲とspan/秘匿の横断不変条件を別コンテキストで確認した。

## ラウンド1（正式review）
- [nit][conv:comment-provenance!] crates/tn5250/src/datastream/control.rs:377 保存応答を後続機能とした古い責務説明 / 対応: applyが保存返信/query intentとcontinuation所有をまとめる分担へ訂正。コメント以外のbyte列は不変を確認

正式独立reviewはmust0/should0/nit1、未解消指摘0。タスク点検の指摘を正式ラウンド件数へ再掲しない。rootは要件/価値/規約/一次根拠を別に確認した。6ACの被覆gap0で、ネイティブな表示適用を後続Sessionへ渡せる状態になり、旧API/初回移行を導入していない。正常NOOPとstartupの役割も原典DS5250.tokenizeDataのopcode0 NOOP分岐を再読して確認し、startup交渉を実装済みとはしない。Root専管の一次照合はF1–F62、未確認と限定情報保持差はresearch/design/decisions/test-resultへ残す。

差分が大きくprivate所有/投影/継続/保存を跨ぐため、レビューガイドwalkthrough.mdを作成する。実装動作の変更が無く、T8の合格済みソースへコメント1行だけ訂正したため、既存の全体試験・実機・GUIを再実行して件数を増やさない。

規約タグの出所注記: AGENTS/コメント出所条項は移行元から適用している。現repoにconvention catalogが無いためapprove reviewのCLIはagents/comment-provenanceを未登録として注意を出すが、指摘自体と適用元は残す。現repoの条項効果集計が成立したとは主張しない。strictは成功した。
