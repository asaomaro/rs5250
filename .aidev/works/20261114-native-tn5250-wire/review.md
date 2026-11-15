# レビュー記録: TN5250 wire

## タスク点検ログ
- T1 round1: 独立delegated点検はCHECK ok / FINDINGS 0。対象は採取器4file、原版契約と独立目標、work内根拠/工程記録。外部source/ACS照合はrootが別途実施。原版採取器作者/独立目標作者とは別contextで点検 [conv:-]

- T2 round1: 独立delegated点検はCHECK ok / FINDINGS 0。対象はcrate/共有model/limits/text/testsとCargo、D15/D16の公開面/依存追加順の訂正。外部資料照合は行わせずrootが原典を確認 [conv:-]

- T3 round1: 独立delegated点検はCHECK ok / FINDINGS 0。対象はbytes/GDS/全定数/AIDと共有tagged試験補助。原典・ACS照合はrootが担当し、点検者には外部source照合を委譲していない [conv:-]

- T4 round1: 独立delegated点検はCHECK ok / FINDINGS 0。対象は装置名/型番/申告・予算API補足・float精度設定と実測根拠。primary source/ACS実行はrootが担当。constructorでroom拒否、派生sessionの確保前検査も確認 [conv:-]

- T5 round1: 独立delegated点検はCHECK ok / FINDINGS 0。対象はNVT共通walker/CP037起動応答/codec-free語彙とCargo・試験。原版/ACS一次照合はrootが担当。source参照名も実メソッド名へ作者訂正済み [conv:-]

- T6 round1: 独立delegated点検はCHECK ok / FINDINGS 0。対象はoptions/environment/設定予算・secret型・追加数値とscope manifest。rootはその後の追加一次照合で旧Failed VALUE省略goalの誤りを発見しD25で訂正したため、round1と修正前OS40成功を最終合格の証拠にはしない [conv:-]
- T6 root一次照合: T1 env-edge-0の16欠落、USER uppercase後の長さ/低byte alias、FailedのVALUE省略を実原典と合成再実行へ照らして訂正。作者/期待値の一致だけでは足りないためgoalを先に更新し、旧値を勝手に正規化して一致させないようmanifestで差を明示 [conv:-]
- T6 round2: D25製品/goal修正・追加ACS失敗2経路・VALUE省略変異の検出後、独立delegated再点検はCHECK ok / FINDINGS 0。修正後の両OS41試験・Node無し実行も成功。点検回数は2/2、rootの一次検証所見を独立指摘件数へ混ぜない [conv:-]

- T7 round1: 独立delegated点検はCHECK ok / FINDINGS 0。対象はduplex/SB engine、opaque token/認証待機/close/各予算と原版/独立goal試験、安全試験、D26/D27の比較境界。原典/ACS一次照合はrootが担当、T7実装作者と安全試験作者とは別context。両OS65試験・Linux compiled8本のNode無し実行が成功 [conv:-]

- T8 round1: 独立delegated点検はCHECK ok / FINDINGS 0。対象はbounded JSON example/独立CLI試験とD28/D29のschema補足。原典/実機照合はroot所有、両OS74試験/compiled各10本のNode無し実行とprivate live replay2回も成功。黒箱試験作者とexample作者とは別context [conv:-]

- T9 round1: 独立delegated点検はCHECK ok / FINDINGS 0。対象は契約README/互換性文書/README/AGENTSと親T10-1未完了追加・親D32。rootはこの後、文字低byte/ENV escape/最終SBとLegacy先頭unitの説明を明確化しD30へ記録 [conv:-]
- T9 round2: root文書明確化後の独立再点検はCHECK ok / FINDINGS 0。製品/API/固定fixtureは不変。rootも6family JSON例をNode無しcompiledへ当て、41相対linkとfixture19,250,258byte/SHA不変を確認。上限2/2で完了 [conv:-]

## 横断点検
- cross round1: CHECK ok / FINDINGS 0。config/retained/percallのowner、UTF16/ENV/final SB、申告/遅延provider、認証token/待機/stash/close/dispatch、GDS/mode下降とfatal event原子性、fixture/override/goals/probe/docsのタスク横断不変条件を独立delegated点検。個別taskの件数には含めない [conv:-]

- T9-1 round1: CHECK ok / FINDINGS 0。直接Nch rulerの独立計測/最大1要素/finally除去と3比較への統一を点検。許容値や製品HTMLは不変。両OSの実anchor3px変異とWindows旧式変異を検出・全byte復旧。Windowsの残るforeground/document focus不成立はT10全体未合格として別追跡 [conv:-]

- T9-2 round1: CHECK ok / FINDINGS 0。owned PID/HWND・client hit・held button・部分挿入UP・利用者入力時のcursor復元拒否を独立点検。mockの所有hit省略/部分UP省略変異を検出し復旧。親のWindows実GUIを直列で2回実行し各5launcher/2helper/4case84step成功。既存focus/trusted条件は不変 [conv:-]

## 最終レビュー
### round1

must=0 / should=0 / nit=0。独立reviewもCHECK ok / FINDINGS 0。taskcheckとは別に全workを確認した。

- 要件適合: coverage AC6件すべてdesign/tasksあり、gap0/no_ac0。AC1〜3は原版とACS根拠を分離した公開wire/pure実装、AC4はtyped上限・閉鎖・opaque token・Debug、AC5はimmutable fixtureとcompiled Nodeなし、AC6は最終両OS302項目と匿名live2runの記録で確認
- 価値適合: 表示/プリンター後続が同一TelnetEngineを利用でき、Node/crypto/socketをpure crateへ持ち込まない。画面や完全Sessionを未完のまま明示し、親全体を閉じない
- 正確性: rootはengine feed/complete/close/send/待機・降下GDS検査、予算とowned error/bytes、bounded probe prewrite/schemaを再読。各taskの原典確認/独立goal/変異と最終試験を照合。独立reviewもclose/token/予算/probe/文書を点検
- 規約適合: rootによる原典直読の記録、独占表現を持ち込まない境界、秘密/本文非保存、他crateから直接import、両GUI直列/厳密focus・trusted、local task commitを確認
- 保守性: protocol/telnet/model/limitsと公開ownerを分離し、auth計算/I/Oをcallerへ残す。補正とJS観測をsnapshotへ隠して混ぜず、互換文書から再実行可能

macOS・実socket/TLS/完全session/画面/UI/IME/印刷などの対象外はtest-result/互換文書からdeliverへ引き継ぐ。複数責務と複雑な状態遷移を持つためwalkthrough.mdを作成する。

- cross round2: CHECK ok / FINDINGS 0。追加T9-1/T9-2を含むshared ruler/両controller/manifest・初期入力と既存focus/trusted/実行順・親の未結線範囲の横断整合を独立点検。個別taskの件数には含めない [conv:-]
