# 決定記録

## D1: 親T10の次の未実装領域をfull×autonomousで進める
- 背景: native画面のworkを23761c1でlocal deliverし、命令適用はまだ存在しない。ユーザーは確認事項があるまで全タスクを自律継続し、taskごとlocal commitするよう指示した
- 決定: 標準表示datastreamと画面適用を次のworkとし、research→design/architecture→tasksで範囲とseamを確定する。初回移行/旧API互換を入れず、新規製品のnative境界を所有する
- 理由 / 代替案: 複数命令・状態機械・公開/秘匿・既存画面基盤へ影響するためlight条件に当たらない。旧screen workやTS型契約へ戻す理由はない
- 影響: dependsOnは20261115-native-screen-model。親T10/全体rewriteは未完了。途中push/PR、host資産変更、秘密ファイル読取を行わない

## D2: 接続直後bufferを実機表示到達の証拠から外す
- 背景: 前work F13のHACL欄count>0待機はlocal既定1欄でも成立し、live proxyで短待ち時のGDS受信0を観測した。5秒待ちと実FFT待ちではGDS表示body881と実入力2欄を別runで確認できた
- 決定: 過去field1の数値は履歴に残し、host表示由来との主張を撤回する。前workのF13/evidence/検証記録/公開手順を同期し、新F7のGDS受信＋FFT2/HACL57を有効な限定観測として採る
- 理由 / 代替案: 接続flag/初期bufferの見た目だけでは表示データ到達を保証できない。原典と新実測が過去記録より上位。旧待ち条件を延長しただけの結果を確定条件にせず、実受信を必須にする
- 影響: source/native試験に変更無し。前workのCargo159/158やACS合成数値は影響を受けない。新workの実機同等性/全書式完成を主張せず、secret/画面payloadを保存しない
