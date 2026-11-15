# タスク検証記録

## T1: 4桁spanと全consumer（2026-11-15）
- Columns One/Two/Fourとcount、残Trail数のforward形検査、wide全spanのhidden和集合、Workの2×wide桁合計を追加。検索endとUnicode form fit/OnlyPureを同期。reference本文は既存共通semanticの全Trailskipを使い新規paired試験で確認した
- Linux/Windows TN5250 all-targets各104試験、fail0。Windows examples事前build/test/clippy成功、Linux fmt/clippy成功。既存101に新model/reference/validation各1試験を追加し、作者scoped39試験。Windows driver display-t1、rootログ /tmp/ts5250-display-t1-windows-summary.log
- Fourの3Trail/plane末端拒否/row跨ぎ/第4桁hidden/重なりfield/Debug/physical match end/row_text/Unicode form幅を直接試験。4変異（closure2桁切断、Trail不検査、searchend2固定、Fourfit2）をassertが検出しsource byte完全復旧後に再pass
- 独立taskcheck T1 round1 CHECK ok/FINDINGS0。rootがcross-workコメント参照を修飾し公開screen文書を同期。新datastream/Unicode producer幅table/欄creation/progressは未実装のままT2以降へ残す

## T2: 作成規則と保持shape（2026-11-15）
- FieldSpecの旧validateを撤去しvalidate_shape/validate_for_creationへ全callerを同期。Screenは正長/範囲/表現shapeだけを要求し、FFW更新後のsigned1桁や現在未定義のTo255も保持する。元の270作成条件の目標はcreation試験として維持
- forwardが未解決の明示targetを選択したときだけ有限走査後InvalidField。既存targetがbypassのfallback/previous比較を維持。保存8layout全体30720query（actual range_exception8をtyped errorに対応）＋SO15360queryを照合。旧native_model_accepted policy flagは不要となりfixtureから除去
- Linux/Windows TN all-targets各106試験、fail0。両OSfmt/clippy/Windows examples成功。新2試験、作者scoped41試験。Windows driver display-t2とroot /tmp/ts5250-display-t2-windows-summary.log
- 4変異（保持へcreation再適用、未解決To fallback、shapeTo0許可、creation signed短長許可）を最終assertが検出・byte完全復旧後再pass。To0の初回変異は他の不正shapeで先に拒否され検出を逃したため、正常範囲len1にTo0だけを置く独立caseへ直して検出した。最初から全変異が検出できたとは記録しない
- globalprogress検査passを除去したためconstructor Workは3n+2f+hidden長合計+2wide桁合計（D10）。exact/one-lessと公開文書を同期。独立taskcheck T2 round1 CHECK ok/FINDINGS0。private frame/命令適用はT3以降へ残す

## T3: private frameと有界projection（2026-11-15）
- datastream専用limits/error、private exact-length frame、DisplayState::new/screenを追加。初期全NullはF21の実session-owned ACSとconstructor/createPlanes bytecodeで確認した。CUの先頭marker/lockを初期状態へ代入しない。NLS/overlay/命令入口/Appliedは後続taskで、stubは無い
- queryは所有者/callerの各min、count→費用検査→emit→同一Screen構築coreを使う。coreは既存Budgetを引き継ぎ、失敗時counterをcommitしない。空frame constructor Work n、query5n、欄あり5n+5f+hidden長。Raw/Text等はcoreで一度だけ課金する
- logical retainedはState header+私有slice、workingは元retained+新Screen header/cells/fields/hidden。exact/one-less/overflow/zero、上限を緩められないquery、再query独立、初期allNull、SBCS SO/SI literal/mixed未対応、hidden/Debugとshared Workを確認
- 新9試験（private5＋integration4）、作者scoped50成功。root Linux/Windows TN all-targets各115試験fail0、Windows examples/clippy成功、作者fmt/clippy成功。rootログ /tmp/ts5250-display-t3-linux.log と /tmp/ts5250-display-t3-windows-summary.log
- 5変異（shared Work reset、query元retained費用欠落、callerのownerlimit拡大、mixed SO/SI fallback、初期をCU化）を全て検出しbyte完全復旧。初回miss無し。独立taskcheck T3 round1 CHECK ok/FINDINGS0
- rootがF22のSave/GDS前置き・同record lock差も二JVMの合成観測で記録した。payloadはRAMだけ、数値8caseをT5/T7へ引き継ぐ。初期ColorPlane0とnative default属性20の表示色同等性は主張しない（D11）

## T4: 標準WTDの区間atomic適用（2026-11-15）
- 完全GDS opcode2/flags0とWCC0のWTDを実適用。SOH/RA/EA/TD/SBA/IC/MC/SF、新規/再利用欄・終端属性、zero-WCCのlock/cursor/home、current effective属性へのfield同期を追加。Appliedはowned Screenのみ、T5で実装するeffects/progressのstubは無い。WEA/NLS/DBCS producer/nonzeroWCC/他制御は具体的にUnsupported
- frame/outputの確保前working予約とscratch transaction、count/emit/Screenの共有Work、失敗後のframe/control/counter不変を検証。operand失敗診断の一時allocationはT5で判明した残件（D18）であり、この時点のnoalloc合格範囲をそこまで広げない。GDSはshared noalloc coreを既存wire入口とDisplayで使い、動的診断allocationをDisplayで作らない（D14、unplanned lookup1）
- 根拠はF23–F31。SBCS表示はdecoded scalarのcontrol/NBSP/C1/FFFD補正、raw1C/1E特例。先頭07のraw保持は5CCSIDでACSと差があり、mixed3のDEL保持も情報保持例外。D13で過去T3のcodec char直接表示前提を破棄した
- 通常数値1395行=initial WTD44+field5+boundary21+control36+plane-end9+全byte1280（重複inputは各artifactの観測行として計数）。1378受理/17 typed拒否。全byteは1274受理、PS text直接一致1271+mixed先頭07情報保持差3、Host07差5、mixedSO/SI未対応6を明示assert。ACS配列例外はnativeのatomic InvalidAddressへ対応
- 新12試験（private7/integration5）、作者scoped67、最終対象25成功。最終sourceでroot Linux/Windows TN all-targets各127試験fail0、Windows examples/clippy成功、fmt/clippy/strict成功。ログ /tmp/ts5250-display-t4-linux-final.log と /tmp/ts5250-display-t4-windows-final-summary.log
- 9変異（forward reuseのFFW更新、field旧hidden維持、literalrun越境guard欠落、pending40clear欠落、GDS typeguard欠落、scratch working予約欠落、NBSP正規化欠落、独立max-return黙殺、SF nextAddr0をSome0保持）を最終assertで検出・byte完全復旧。GDS typeguardの初回は別の不正headerで拒否されmissしたため、LL/他header正常のtypeだけ不正caseを追加して再検出。初回全検出とはしない
- 独立taskcheck T4 round1 CHECK ok/FINDINGS0。初回freeze報告後に作者がSF0-sentinelを最終補正したため、点検者へ通知し最新差分を確認、root両OSを取り直した。先行runを最終sourceの合格へ読み替えない
- SOH bidi/自動画面反転/resequence/短extended5/6、CCSID無し独立max-return、290表示mode/1027 converterは明示した後続。完全READ/Session/GUI/実機echoの完成を主張しない

## T5: WCC/controlと協調的message継続（2026-11-15）
- GDS noop/invite/output/restore/immediate/read-MDT/cancel/msg light、WCC全bit、CU/CUALT/CF/ROLL/READ intent、WEC21/22・ackを追加。Appliedはowned Screen/effects/Progress、Effect ErrorMessageとMsgWaitingを区別する。実READ bytes/Save/query replyはT7/後続で、成功stubは無い
- MDT metadataとphysical MDT/field flagsを別に保持。通常attr再書込・literal上書き・CF・before-start SF・start0の非一致をF34の14caseに揃えた。messageはflat COLS範囲、clampした保存/書込位置とsubset復元を使い、nested WEC/active message中geometry変更は明示したtyped拒否
- continuationは一つのArc tape＋既読WCC/offset＋Ledgerを所有。prefix commitはdeferred WCC effects/EOR unlockを実行せず、ack失敗時はmessage/frame/tape/counterの全状態を維持する。fatal ContinuationFailedは固定型causeで、自動retryしない。再suspendでtapeを複製せず、新headerを再実行しない
- Work/Working/input/commands/effectsは同じrecordで累積。projection出力のCells/Fields/Raw/Textだけを明示区切り、Workはresetしない。owned状態とscratch/message/effects/出力/tapeの予約、exact/one-less、複数wait、失敗時不変を確認（D17）
- 保存numeric824行=WCC512+control9+MDT256+lifecycle14+GDS17+message6+非空region10。明示したnested/geometry境界をACS成功へ偽装せずtyped拒否とし、既存T4の未実装期待を実動作へ更新した
- 新13試験（unit12＋allocation専用integration1）。最終Linux/Windows TN all-targets各140試験fail0、両OSclippy/Windows examples成功、fmt/strict/diff-check成功。rootログ /tmp/ts5250-display-t5-linux-final.log と /tmp/ts5250-display-t5-windows-final-summary.log。先行139試験のrunは修正前で最終合格へ加算しない
- 9初回変異（Work reset、suspend時WCCflush、累積effects reset、累積commands reset、tape再複製、ack失敗message消失、physical MDT無視、clamp保存/書込位置分離、Reader byte guard除去）を全検出。点検修正後4変異（Alarm先行、Cancel read_pending残留、空immediate文脈未初期化、Cancel flag2=80）も全検出・byte完全復旧。初回miss無し
- 専用integrationのTLS global allocator計測は、malformed GDS3入力0alloc、truncated WCC/SBA/TD/SOH4入力はscratch cell配列1allocのみ。Reader guard除去は同じTruncated型でも余計な動的診断allocationを検出して失敗。logical WorkingとRSS/allocator余白を混同せず、T4の診断残件を修正した（D18）
- 独立taskcheck round1 must1（MW/Alarm順）、round2 CHECK ok/FINDINGS0。root一次点検のCancel flagと空GDS文脈、既存builder利用も同期。Cancelはflag2=0、Saveは後続flag2=80。残るNLS/Unicode/保存/完全READ/Session/新UIへ進む
