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
