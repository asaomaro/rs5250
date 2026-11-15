# 決定記録

## D1: SCSへ進む前に残るbaseの共有契約を完了する
- 背景: EBCDICを完了したが、SCSや端末群が使うlogger/装置属性等の共通機能が残る
- 決定: pureな残りをnative-base-supportで実装し、TCP設定の実socket適用はtransportの後続に分ける
- 理由 / 代替案: 原版tcp-keepalive.ts自体は引数の検証だけであり、不要なI/Oをbaseへ導入しない。共有loggerの複製や原版契約の欠落を避ける
- 影響: 親T9全体はSCSが残るため未完了。各task commitの成功後、停止せず次へ続ける

## D2: live bindingsを任意Rust値の共有mapとして保持する
- 背景: 実利用はcomponent文字列でも公開Recordは広く、原版はbindingsの後からの変更を観測する
- 決定: Arc/RwLock mapのBindingValueをArc<dyn Any+Send+Sync>とし、typed get/insertとsnapshotを提供する。String限定/JSON依存は採らない
- 理由 / 代替案: 任意値とlive共有を維持し、baseのruntime依存0を保つため。型のSend/Syncとstatic制約、JS object identity全体のFFIは境界として明記する
- 影響: アプリのsinkが必要な型を読み、baseは値を自動整形・出力しない。callback/旧値Dropをlock外へ出す構造をarchitectureで固める

## D3: 値型とtyped入力の境界を原版実行範囲と分ける
- 背景: deviceは原版で共有mutable object、TCPの宣言外containerにもJS特有の既定適用がある
- 決定: RustのDeviceEnvは値として返し、TCPはOption<f64>のtyped optionsを検証する。JS宣言外は観測を残し親T13へ対応を保持する
- 理由 / 代替案: 既存JS動的型の全FFIをpure baseの小workへ紛れ込ませず、値/拒否を正確に検証するため
- 影響: baseの値の意味は維持し、参照identityや外部TS APIの全互換は主張しない

## D4: 対抗レビューで指摘された非整形式messageも保持する
- 背景: 対抗レビューround1 should1件。&strだけのlogger/hint案は原版string宣言内の孤立surrogateを表現できず、境界も未記載だった。F12でrootも確認した
- 決定: 整形式の便宜入口に加え、LogMessageの借用UTF16とChildLogger各level_utf16、socket hintのUTF16入口を設計に追加する。fixtureのmessage/code/binding stringはunit配列で保持し全level/既知未知hintへ再生する
- 理由 / 代替案: 未実装の新loggerで既知の情報損失を持ち込まず、baseの既存Vec<u16>契約ともつながるようにする。&str限定としてT13へ先送りする案より、設計段階で表現を確保する方が後のtrait変更を避けられる
- 影響: 既存ErrorCode/As400Errorの型は変更せず、新しいlogger/hintだけを拡充する。借用messageはcall内だけ保持し、sinkが保存するときは所有値へ移す。runtime依存0を維持する
- 再点検: 対抗レビューround2は0件、内部doccheck design round1/2も各0件

## D5: callbackと旧値Dropの寿命を構造設計で固定する
- 背景: 共有loggerのfactory/任意型値は再入可能であり、単純なglobal setterでもDropの位置がdeadlockを生む
- 決定: architectureを挟み、短いguard、Arc snapshot、callback/旧値Dropのguard外実行、borrowed messageとアプリI/O所有を明記する
- 理由 / 代替案: ログ入口の一元化だけでは寿命の不変条件が読めず、childや各protocolで別々に同期を足す危険があるため
- 影響: loggerを独立taskとし、有限child probeとthread/panic/Drop変異を受け入れ条件へ具体化する

## D6: 依存をserialに保ち、最終OS確認はtestで消化する
- 背景: lib/契約を共有するtaskを並行すると点検とcommit範囲が混ざる。T6は実装差分を持たない最終検証である
- 決定: T1〜T5を各local commit後に順に消化し、coding承認時のT6未チェックは許容する。T6はtest工程で完了する
- 理由 / 代替案: タスク別履歴と独立点検を維持し、最終検証を実装完了と混同しないため
- 影響: T6をtaskcheck件数へ足さず、test通過前のdeliverは行わない

## D7: ローカル着地後もSCSへ連続して進む

- 背景: 全6task、両OS試験/native起動と5観点/独立reviewを完了した。remote/既定ローカルbranchは存在せずtrackerはnone
- 決定: タスクcommitの履歴を保持し、工程記録を追加local commitしてdeliverする。push/PRはユーザー指定どおり移行全体の最後にまとめる。次workはSCSの要件・原典調査から始める
- 理由 / 代替案: 区切りで停止せず、途中の公開/移行全体の完了宣言を避けるため。remote/既定branch比較とticket検査は実施不能/対象外として省略した
- 影響: T9-3だけ完了し、親T9と後続の全提供形態/移行/配布は未完了。共有寿命のwalkthroughを残す

## D8: 旧Node互換の採用判断を新規ユーザー方針で置き換える
- 背景: 2026-11-15ユーザー指示で、旧Node版互換・本体内移行は不要、新規利用者向けでよいと確定した
- 決定: 本workの旧公開API/JS型/保存形式/旧Vue bootstrapへの一致を要求した判断は撤回する。最新native仕様と検証は `20261115-native-fresh-install` のdesign/decisions/task-resultsを参照する
- 理由 / 代替案: 最新のユーザー方針が過去判断に優先する。ACS/実機のwire・文字変換・印字と安全の事実は維持するが、旧表現を受理するadapterや自動移行を本体へ残す根拠にはしない
- 影響: ここまでの検証件数と観測は当時の履歴として残す。現行API/通常試験/GUIの合格をこの旧件数だけで主張しない。必要なconverterは別プログラムであり今回は作らない
