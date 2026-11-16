# 決定記録

## D1: 親T11をfull×autonomousで開始し、表示入力workの未完検証は保持する

- 背景: ユーザーは全移行の自律進行を許可し、Screen-saverの解除をこちらでも試した後、難しければ別作業へ進めるよう指定した
- 決定: 前work1713dc8 checkpoint/clean確認後、完了済みbase-support/ebcdic/scsに依存するhostserverを開始。表示入力のT10/AC6/正式工程は未完であり本workの完了へ混ぜない
- 理由 / 代替案: hostserverは端末と同位の独立領域なのでTN5250やWindows帳票入力desktopを待つ必要が無い。新API/プロトコル/I/O/秘密を跨ぐためlightを選ばずfullとし、既存ブランチ/各task local commit/最後にpushというユーザー方針を維持する
- 影響: 本workrequirements以降を進め、原典/実機はroot、内部整合点検は別contextで担当する。Source/JTOpenライセンスや未確認の挙動を知識で埋めない


## D2: 全体境界を凍結し、詳細原典調査を独立full workのゲートへ置く

- 背景: F13–F20で一般host/SQL/program/QGY/NP/IFS/DTAQ/DDMの責務と接続可否が分かった。一方、全serviceの具体的wire/値/副作用まで1つの設計へ同時に確定すると巨大な未確認表を作る
- 決定: 本workを親T11の統合ownerとし、単独検証・デリバリ可能なpure認証/frame、接続、各service/workflowを別のfull×autonomous workで実装する。各workはrequirements/research/design/必要architecture/tasks/coding/test/review/deliverを通り、未読原典をcodingの推測で補わない。本workは全service終了前にAC/親T11/正式deliverを完了にしない
- 理由・代替案: nested subtaskはdesignを継承してresearchを持てないので、この段階で詳細が未確認な独立serviceをそこへ押し込まない。全wireの一括設計やread-onlyだけで親を完了する案も採らない。全体設計で固定するのはowner、機能coverage、依存、共通の失敗/秘密/資源規約と統合検証である
- 影響: tasksに具体的な独立workと終了条件を列挙し、各完了・ローカルcommit後に次へ進む。調査済み/未確認の境界はresearchとservice-anchors.mdに残す。新しい利用者判断が要る条件が来るまでは自律継続する


## D3: DDMの交渉経路を全体フローでも分岐として明記

- 背景: architecture独立点検R1で、module表はDDM専用とする一方、処理フローが一般sign-onを全service共通に見せる指摘1件があった
- 決定: 一般hostの属性/資格認証/開始とDDMのEXCSAT/ACCSEC/SECCHKを明示分岐にする。必要な認証metadata照会はDDM詳細designで定め、一般7002 bootstrapを継承しない
- 理由・代替案: research F19の専用securityとdesignのI/Oだけを共有する境界を、全体フローから誤読できないようにする
- 影響: 文書の該当stepだけを修正。DDMの詳細原典/実機確認は独立full workで行う契約を維持する

## D4: tasks点検前の構造行書式修正を記録

- 背景: tasksを最初に生成した際、対象/依存/AC行に箇条書きのハイフンを付け、coverageがAC未検出の19gapを報告した。同じshellの次コマンドがdoccheck startまで進んだが、この時点では点検を委譲していなかった
- 決定: ハイフンを除去し、coverage strictで12task/7AC/構造・被覆gap0を確認してから、修正済みtasksのみを別contextへ委譲した。返却はCHECK ok/FINDINGS0だった
- 理由・代替案: CLIのstart時点から96byte変わったnoteを隠さず、点検後の指摘修正と混同しない。存在しない独立指摘を1件に数えることもしない
- 影響: 未修正tasksを承認していない。以降の依存するCLIはrootのexit code確認後に順次実行する
