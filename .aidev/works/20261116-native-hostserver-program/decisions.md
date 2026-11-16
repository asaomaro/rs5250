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
