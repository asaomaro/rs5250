# 判断記録

## D1: 公開境界の契約を独立したfull workで整理する
- 背景: 親T8の前提と純粋baseの完了後、サーバー/各クライアントの互換面を確認する必要がある
- 決定: full × autonomousで公開面・WSの型と省略・代表的な合成応答を整理し、各機能の実装へ繋ぐ
- 理由・代替案: 入口一覧だけで全payloadの互換を証明したことにせず、未確認を残す。実ホストや既存利用者の設定をfixture採取に使わない
- 影響: 親T8は網羅範囲を確認するまで未完了。個別work着地後も移植全体の次タスクへ継続する

## D2: 採取は新しいsnapshotへ出し、既存baselineを直接更新しない
- 背景: 複数JSONの採取が途中で失敗した場合に完成済みbaselineを部分更新させたくない
- 決定: output-dirは未作成のものに限定し、採取/検証成功後に対象JSONだけをbaselineへ反映する。fingerprint保存と資格情報hashの禁止を別に明記する
- 理由・代替案: 既存ファイルへの上書き/複数renameの取引を増やすより、新規snapshotを比較して取り込む方が失敗時の元データ保持を明確にできる
- 影響: design doccheckのhash分類指摘を修正。CLI/READMEも同じ前提とし、参照用の一時領域だけを後始末する

## D3: 実登録・宣言・実応答を別タスクで直列採取する
- 背景: 同じJSONへ根拠の異なる観測を混ぜると、型witnessを実行成功と読めてしまう
- 決定: T1〜T3で出力を分け、T4で保存済み契約とRust初期APIを検証、T5でcoverageを同期する。T6はtest工程で消化し、coding承認時は未チェックを許す
- 理由・代替案: 共通採取器を共有する小〜中規模の変更であり、subtaskを増やさず検証可能なタスクのコミットで刻む
- 影響: 未対応のpayloadや実操作はcoverageに残る。workの完了と親T8全体の完了は、最終的な網羅範囲で区別して判断する

## D4: 複数JSONの共通出所を同じ採取時点へ同期する
- 背景: T2/T3でTypeCheckerや実行fixtureの参照ファイルが加わると、metadataのsource fingerprintsも増える
- 決定: 全てを採った後でmetadataを確定し、同じsnapshot内の全JSONへ付ける。T2のsurfaces.jsonは共通metadata等の同期対象に含める
- 理由・代替案: 同じ採取器から出たファイル間で出所が異なる状態を残さず、各タスクの差分範囲も先に明示する
- 影響: T2は既存surfacesの採取内容を変えるタスクではない。fixtureの被覆記載は後続T3/T5で同期する

## D5: 非整形式UTF-16のwire差を未対応として明記する
- 背景: research F11でNode JSON.parseとRust serde_json::Valueの差を実行確認した
- 決定: 通常の型witness payloadは整形式Unicodeとし、lone surrogateをlossy変換して期待値へ紛れ込ませない。T3ではraw JSON文字列で原版の受理を記録し、Rust wireの扱いをT13対応待ちへ残す
- 理由・代替案: 孤立unitを含む値をRust Stringへ強制変換すると情報を失う。型の閉包が揃っただけで全てのJS文字列に互換と主張しない
- 影響: 仕様の対象を勝手に狭めて差を消す判断ではない。差異を契約baseline/coverageに残し、製品互換を完了する前に対応する。ユーザー判断を今必要とする変更は行わない

## D6: TypeCheckerが読んだ現代の宣言拡張子をmetadataへ追加する
- 背景: T2の型閉包とvirtual source検査は通過したが、最後の宣言fingerprint採取でZod等の.d.cts/.d.mtsが既存の拡張子許可に弾かれた
- 決定: metadataの許可へcts/mtsを追加する。秘密ファイル名/root外拒否/Windowsの環境変数保持は変えない
- 理由・代替案: 出所の宣言を捨てて通すより、TypeScriptの実入力として明示的に記録する。新しいschema kindや実行機能は追加しない
- 影響: T2対象にmetadata.mjsを追加した。想定した対象からの追加探索1件としてcodingのunplanned_lookupsへ記録する。二重baselineの共通metadataも再採取する

## D7: WSの実入力境界をhandler全体と別に採る
- 背景: T2のfield番号はTS宣言上numberであり小数も許す一方、実行時にはws-field-ref.tsの整数検査がある。未openのWSだけではこの検査に到達しない
- 決定: pure境界関数の合成観測を別分類で採り、container/entry/valueの検査範囲を区別する。値の存在とnullも区別する
- 理由・代替案: 実sessionを作って検証位置を迂回するより、同じ実関数を純粋に観測する方がホスト不要の境界を明確にできる
- 影響: T3で既存アンカーに足りなかったhelperを追加探索1件として記録する（D6と合計2）。製品の入力規則を変更せず、fixtureの根拠をresearch F12/A7へ追加する

## D8: 旧Node互換の採用判断を新規ユーザー方針で置き換える
- 背景: 2026-11-15ユーザー指示で、旧Node版互換・本体内移行は不要、新規利用者向けでよいと確定した
- 決定: 本workの旧公開API/JS型/保存形式/旧Vue bootstrapへの一致を要求した判断は撤回する。最新native仕様と検証は `20261115-native-fresh-install` のdesign/decisions/task-resultsを参照する
- 理由 / 代替案: 最新のユーザー方針が過去判断に優先する。ACS/実機のwire・文字変換・印字と安全の事実は維持するが、旧表現を受理するadapterや自動移行を本体へ残す根拠にはしない
- 影響: ここまでの検証件数と観測は当時の履歴として残す。現行API/通常試験/GUIの合格をこの旧件数だけで主張しない。必要なconverterは別プログラムであり今回は作らない
