# T9検証（最終検査中）

Source観測とnative合格の計数は分離する。8fixtureは旧roundtrip12、新規単発222行、4sequencecases/520steps。Source例外6行は通常parityを主張せず、D48回復/拒否と情報保全を別に検証する。T9新Sysreq18試験、既存private/public回帰を含む全workspace検証を実施する。

## 初回診断と訂正

初回型エラー/旧saved::plan引数を修正。rootの引数誤適用は即訂正。runtime5failはinsert/overwrite setup、Source例外4行の通常比較混入、canonical scratch式、current hidden宣言の重複mask費用、累積Working既定不足だった。mask修正で既存9606/9605強境界を維持した。saved cursor active guardも追加した。D50既定32MiBに合わせた旧4MiB固定期待値を同期し、新small明示4MiB回帰はprefix/cells/status/pending counters保持を確認する。

D50測定は130入力Enter前Working27,262,747/Work4,746,897/InputBytes145。RSSでもallocator peakでもなく論理累積。32MiB正常130＋Enter＋待機record再開と、明示128MiBの全4Source連続caseを確認する。

## 独立点検

R1 must1: preflight形/単call予算までfatal化。outerで形検査後にtrialを開始するよう修正し、修正前1試験runtime失敗→修正後成功をroot確認。座標/bytes0/commands0分類と同pendingで後続X/Enter成功を検証。

## 変異

13件の実在分岐変異は最終すべてruntime検出、compile failure0、元bytes/hash完全一致をroot確認。最初のfixture選択ではaliasとinactive-prefixの2件が生存（first-run記録を保存）。aliasはNetRestore前のlifecycleを対象へ訂正して検出。inactive-prefixはsnapshot active=normalでも既訪問alt tailを持つケースを追加して検出。新試験の初回はCU由来のlockでResetが抑止されたため、normal self-save前に通常WTD unlockを明示し、実復帰を試験した。製品の正常分岐変更はこの補強には不要だった。

13件対象: overlay終端、Snapshot host alias、inactive prefix、新visited tail、saved cursor境界、sender内部Null/flag/maxReturn0、累積Ledger、Sysreq wait reason、snapshot秘匿、nativeSaved実physical境界、READ host表。詳細はt9-mutation-results.json。preflightは別red→greenであり13変異へ加算しない。

実機/GUI/Windows/Node無しcompiled replay/Session/UI/IME/host受理は今回T9単位合格へ含めずT10/後続で確認する。

## 最終結果

workspace42 binaries /412pass /0fail /0ignored /warnings0。workspace build、TN5250 examples、SCS examples、all-target test、clippy -D warnings、fmt --check、diff --checkはすべてexit0。T9 R2はCHECK ok/FINDINGS0。source fingerprintはt9-source-sha256.json。T9のみチェックし、正式coding/test/review/deliverは未承認のまま次T10へ進む。
