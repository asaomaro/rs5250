# 判断記録: native database

## D1: GUI条件待ちの間、独立するSQL workをfull×autonomousで始める
- 背景: 利用者は全移行taskの自律継続、Node.js排除/Tauri採用、新規利用者向けで旧互換/移行処理不要、Windows必須、各task local commit/最後だけpushを指定している。native-hostserver-programはbf57a73にSource/native実機と全体回帰をcheckpointしたが、Windows Screen-saver/入力拒否5でGUIと親test/review/deliverが未完了である
- 決定: 外側20261116-native-hostserver/tasksの作業順序とT5を正典とし、deliver済みT3 clientにのみ依存するdatabaseの要件/調査を進める。program完了へ依存させず、逆に条件不足のT4を完了へ書き換えない。新規workはfull×autonomous、追加必須判断が出るまで既承認の範囲で進む。GUI解除を確認したら追加許可無しで保留検証へ戻る
- 理由・代替案: 同tasksは条件不足のとき着手可能な独立task先行を明記する。SQL protocol/値/LOB/transactionと取消/副作用は未確定で、lightの振る舞い不変条件を満たさない。charter.mdは存在せず紐づけ確認は不要。新work/工程/承認はCLIで記録し、workの日付はCLIが生成した20261117をそのまま使う
- 影響: dependsOnはnative-hostserver-client/base/ebcdicだけとし、未完了の全体hostserverを依存にして循環させない。rootがACS/外部一次資料/実機/Cargo/両OS/工程/commitを所有し、委譲は内部doccheck/内部Rust authorとread-only点検だけ。途中push/PRなし、元repo/vendor/秘密は追跡しない

## D2: 要件を詳細仕様と混同せず、actor/価値とACを対応させる
- 背景: 既存sourceのService::Database/認証済みConnectionとSQL module不在をrootが確認し、外側T5/Source索引だけを起点に要件を書いた。文書独立R1は指摘0だったが、~~rootが必須のユーザーストーリー節の書き落としを発見した~~（D3で撤回）
- 決定: ~~業務開発者/大きい値の利用者/運用・workflow開発者の3storyと価値を補足し、AC1〜AC7をID参照した~~（D3で重複を撤去）。R1の0件をroot自己補正へ加算せず、補足後の内部一貫性をR2へ戻す
- 理由・代替案: ユーザーの継続指示と外側凍結scopeから要件は決められ、現時点でSQL利用の新たな必須判断は無い。ただし詳細SQLDA/LOB/transaction・取消/数値/CCSID/予算/安全liveは未確認であり、原典調査前に実装方式を断定しない
- 影響: requirements独立点検を通してからlocal commit/clean確認し、researchへ進む。通常Cargo/compiled試験へACS/Java/Node/live依存を持たせず、vendor/実wire/秘密はリポジトリに入れない

## D3: 実在するstory節を正典にし、rootの重複追加を撤去する
- 背景: 独立doccheck R2はshould1を指摘した。現物requirementsには既にUS1〜US4の4storyがあり、rootが追加したUS1〜US3との二重定義になっていた。D2の「欠落」は現物と矛盾するため撤回する
- 決定: 元の4story/価値/AC対応を維持し、rootが追加した二つ目の節だけを撤去した。heading1箇所・US1〜US4各一意・story側AC集合と完了条件AC1〜AC7の一致を機械検査した
- 理由・代替案: 点検結果は修正前にfindings1としてCLIへ記録済み。maxDocCheckRounds=2を超えて新たな第三roundを回さず、最小補正とroot照合を記録し、次工程/正式reviewでなお再点検できるよう履歴を残す。R2の指摘を0へ書き換えない
- 影響: 上流根拠/Scope/公開contractは変えない。要件を承認してlocal commit/clean後、詳細未確認をresearchへ引き渡す。GUI保留のprogram workと外側T4は未完了を維持する
