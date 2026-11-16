# 決定記録

## D1: 親T4を独立full×autonomousとしてrequirementsから進める
- 背景: 親T3/native-hostserver-clientは339ba7eでformal test/review/local deliver済み、task別履歴を保持してclean確認した。次の先頭未完了は親T4で、現物にprogram/command/PCML moduleは無い
- 決定: native-hostserver-programをfull×autonomousで作成し、requirements→research→design→必要architecture→tasks→coding→test→review→local deliverを進める。技術・原典/実機で解けることを利用者へ質問して止めない
- 理由 / 代替案: 既存接続の成功は業務呼出しの完成でない。値/ABI/外部記述/副作用/所有が跨がりlight条件を満たさない。charterは存在せず、新規work/branch作成の追加確認は持続する自律指示により省く。既存feature branchを継続する
- 影響: 依存はclient/base/ebcdicのdeliver済みwork。PCML/圧縮/DSL/ABI/実機専用資産は調査前に実装方式を固定しない。rootが原典/実機/Cargo/OS/工程/commitを所有し、内部Rust/文書点検だけを委譲可。途中push無し、確認事項が必要な時か全体完了まで継続する

## D2: 旧GUI保留の現行事実を親台帳へ同期する
- 背景: 親tasksのリスク欄が当時のWindows GUI保留を現行のまま残していた。display-inputは6c911e4でtrusted-inputを含めdeliver済みであり、H1 T7でもWindows launcher5は成功した
- 決定: 親の古い保留記述を取り消し線で残し、解消したwork/commitへの参照へ更新する。過去researchのScreen-saver観測とその失敗を消さない
- 理由 / 代替案: 現行taskを過去の環境状態で阻害せず、H1 launcherとSCS trusted-inputの観測母集団も混ぜない
- 影響: 新規programの要件/実装範囲は不変。親T4のチェックは当workの正式deliver後だけ行う

## D3: 機能索引で判明したcommand定義/構築とmessage受信を要件へ明示する
- 背景: researchでrootが旧command packageの公開export索引を確認し、command-template/build/run（定義取得/型に基づく構築/cache）とmessage-receive（選択/待ち/既読/除去）が単なる返信診断とは別機能であると判明した。ACS実RemoteCommandImplRemoteにもQCDRCMDI呼出しがあることをroot直読した
- 決定: 親T4のcommand/メッセージの機能範囲として要件へ明示し、Source/原典で詳細と副作用をresearchする。旧NodeのAPI/値/Config表現は継承しない
- 理由 / 代替案: 返信メッセージのdecodeだけでmessage受信を実装済みとせず、command定義/安全構築を置き去りにしない。受信の除去/既読化は副作用であり、名前からreadonlyと推測しない
- 影響: requirementsへ差し戻しR2で内部点検する。7ACのIDと目的は不変、AC1/AC2の対象を具体化。native codingはまだ開始しない。PCML/command定義を別socket serviceにしない


## D4: message受信の誤ったAPI分類を原典で訂正する
- 背景: requirements R2の「program message受信」はrootが機能名から分類を取り違えた。旧索引message-receiveの実対象はQMHRCVM。実ACS MessageQueue.receiveもQMHRCVM、IBM公式はこれを非program message queueと定義し、QMHRCVPMとは明確に区別する（research F15）。過去の用語を根拠に別APIを追加しない
- 決定: ~~program message受信を対象とする~~ → 非program message queue受信（QMHRCVM）へ用語を訂正する。元の選択/待ち/既読/除去の機能と7ACは維持する。program callの返信診断とqueue受信は別物のまま
- 点検上限: requirements doccheckはR1/R2を消化済み。訂正後の3回目はCLI上限に従って実施せず、同工程のゼロ指摘を再計上しない。訂正差分とresearch F15の対応はdesignの独立内部点検と正式reviewへ申し送る（protocol-check上限時fallback）
- 影響: QMHRCVPMを要求範囲へ増やさない。原典読取・公式調査の既読分は両APIを混同しないための証拠。製品コードは未着手


## D5: queue REMOVE後のkey一致を誤った試験前提として破棄する
- 背景: own QTEMP liveのSource高位REMOVEは正常に本文を返しqueueを空にするが、keyが受信前と異なる。3つのpayload長・2fresh接続で再観測した（research L4/L5）。keyの値/意味は記録/推測しない
- 決定: ~~REMOVE後のkeyは受信前と一致すべき~~という試験条件を撤回する。除去後keyの無効、返却本文とqueue状態、cleanupの成立を検証する。FIRSTはSource高位receiveでは未許可なのでdirect program API経路で測る
- 影響: 先行失敗receiptは残す。Source失敗をnative成功として扱わず、後続nativeの結果型でkeyの有効性と生データ保存を区別する
