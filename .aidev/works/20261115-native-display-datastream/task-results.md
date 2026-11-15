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
