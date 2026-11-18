# 検証記録: SQL pure wire / metadata / rows

この時点ではcodingタスクの証拠記録で、正式test工程は未開始・未承認です。T9/cross後にfull package/workspace・必要examples/smokeを含めて正式検証を追記します。

## T8: marker binding

- 最終Linux/native Windows MSVC: SQL libraryと全database/numeric_allocationをdefault215/client254、各15bin、failed0/ignored0。doc44、client examples build・all-targets Clippy・fmt check成功
- 両OSのcompiled15bin/client254をnode/npm/npx無しPATHで再実行して成功。Java/実ホストを通常testへ要求していません
- 独立taskcheckはR1 should1（行幅の負境界がValueBytesと重複）、修正後R2 findings0。複数fieldのstride8/value4をRowBytes4/ValueBytes4で拒否し、count/encodeの原子性を確認
- verification/t8-mutations.json:24意味変異すべてruntime failure、source完全復元。NULL/default/unassigned/output、指標/方向/型、header/field/work/retention/current cap、request出力bitとLOC echoを別々に反証
- verification/t8-mutations-initial.json: header変異の型推論compile失敗を記録。最終runtime反証へ数えず、変異表現を修正して全24件を同じsnapshotから再実行
- 初回のfixture helper shadowingによるcompile失敗とClippy tuple指摘はD54のとおり点検前に修正。最終行列は修正・反証・復元後のものです
- 証拠: verification/t8-linux.json、t8-windows.json、t8-mutations.json。Sourceの別条件実測/初回未解決は親research F56–F59と親verificationの別receiptを参照

実際のRust SQL会話、CALL/output marker、LOCのremote能力/寿命、全workspace/GUIの合格を主張しません。正式test/reviewと03/04/06・親統合の範囲を残します。R2後の変更は原典class/methodの参照コメントだけで、実装/test semanticsは変更していません。


## T9: LOB pure request/reply

- 最終Linux/native Windows MSVC: SQL library＋全database/numeric_allocationのdefault230/client269、各16bin、failed0/ignored0。doc49、client examples build・all-targets Clippy・fmt check成功
- 両OSのcompiled16bin/client269をnode/npm/npx無しPATHで再実行して成功。Java/実ホストを通常testへ要求していません
- 独立点検R1 should1（返信DATAの初回ChunkBytes負境界不足）、修正後R2 findings0。Graphic宣言2/実4byteを上限3で拒否・4で受理し、失敗時ledger完全復元を確認
- RLE wrapperのlogical CP380f/3810を再展開せず解析し、保持expanded allocationの現在capも検査
- verification/t9-mutations.json:26意味変異すべてruntime failure/source完全復元。unit、prefix/byte長、column role/ordinal、bitmap/truncate、empty/unknown/negative、total-vs-chunk、初回/current cap、native headers/scratch、RLE、offset clampを個別に反証
- verification/t9-precheck-initial.json: 初回Clippy、root期待workの7slot漏れ、追加RLE fixtureの相互関係を満たさないpolicyを非合格として分離。製品を弱めずtest helper/期待式を訂正し、最終検証は修正・反証・復元後のもの
- 親research F60と親verification/source-lob-wire.json: Source network無し2fresh・各10packet/返信getterの別証拠。初回literalのFFFF接頭辞不足も別receiptへ保存

T9完了時も正式testは未開始です。crossと正式full package/workspace/smokeの結果を後から追記します。実通信、remote資源の権限/寿命、stream decoder、GUI等は03/04/06・親統合の範囲で、pure検証から合格を補完しません。


## cross: 共有backing容量とviewの補正

- cross R1 must1: retain_parameterの新しいviewが、旧policyで受理した大きい共有backingを現在capで再検査しなかった。共通checked_view_rangeへ実capacity/kindとscalar/record別のview capを集約し、公開sliceも同じ核を使う
- 新規回帰2件: Frame/ExpandedのCP50・論理frame96・実capacity256をcap64/128で拒否/actual capで受理。Frame/Expanded/Rowのspare capacity、空view、scalar ValueBytesとnon-scalar record capの独立、失敗時ledger不変を確認
- 6意味変異すべてruntime failure/source完全復元。cross R2 findings0
- 最終両OS SQL対象default232/client271/doc49、compiled Node無し271/16bin、examples/Clippy/fmt成功。証拠: verification/crossfix-linux.json、crossfix-windows.json、crossfix-mutations.json

この補正までの記録はcoding内の検証です。full workspaceと正式smoke/レビューの合格は、正式test工程の結果として別途追記します。
