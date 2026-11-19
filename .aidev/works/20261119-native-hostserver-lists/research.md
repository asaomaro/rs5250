# 調査 — IBM iのオブジェクト・ユーザー・ジョブ一覧

## 質問

- Q1。ACS同梱のどの入口が一覧を開き、項目を取り出して閉じるか。
- Q2。ホストが返す件数・状態と次ページをどのバイトで区別するか。
- Q3。現行製品のオブジェクト、ユーザー、ジョブの項目をどの形式で得られるか。
- Q4。安全に選んだ実機対象で、非公開の一覧ハンドルを同じ会話で取得・再利用・閉鎖できるか。
- Q5。既存のRust Programのパラメーター、接続所有と出力予算をどこまで共有できるか。

## 確認した事実

### F1。ACS同梱の入口

`acsbundle.jar` の `lib/jt400.jar` から `ObjectList`、`UserList`、`JobList`、`ListUtilities`、`User` を取り出してCFRで直読した。先行調査が使用したJTOpenのバイナリとこの5クラスは同じバイト列だった。`load` は対象のQGY APIで一覧を開き、`getObjects`／`getUsers`／`getJobs` は `ListUtilities::retrieveListEntries`、`close` は `ListUtilities::closeList` を使う。いずれも対象の一覧を同じSystem接続で扱う。成果物はリポジトリ外に保持した。

Sourceは初期レシーバー長0、取得指定−1で開き、必要になった行を取得する。`ListUtilities::waitForListToComplete` は完了待ちにレシーバー長・件数・開始位置が0の取得を使い、待機時間に上限がある。同期の指定でも巨大な一覧では構築途中があり得るという実装上の分岐がある。Sourceは通常の完了・構築待ちの扱いを持ち、対応外の構築状態を通常結果に変換しない。[IBM i Get List Entries](https://www.ibm.com/docs/en/i/7.5.0?topic=q-get-list-entries-qgygtle)

### F2。一覧情報と継続

| オフセット | サイズ | 意味 |
|---:|---:|---|
| 0 | 4 | 合計件数 |
| 4 | 4 | 今回の返却件数 |
| 8 | 4 | 同じ会話のハンドル。そのまま送る生の4バイト |
| 12 | 4 | 固定レコード幅 |
| 16 | 1 | 受信した情報の確度 |
| 30 | 1 | 構築状態 |
| 32 | 4 | レシーバーの返却バイト数 |
| 36 | 4 | レシーバーの最初の行番号 |

一覧情報は80バイト。合計と今回の件数は別で、先頭行番号は1始まり。`QGYGTLE` は `(件数, 開始位置)=(0,0)` で状態だけを返す。正の件数と開始位置でその位置からの行を返す。−1開始は完了待ちや末尾を取る特殊値である。`QGYCLST` はハンドルとエラー情報を引数に取る。実機で幅を保持したまま0行、1行、2ページを観測した。閉鎖後に同会話で状態取得を試すと `GUI0001` が返ることを、直接経路の全ケースで確認した。[IBM i 一覧情報形式](https://www.ibm.com/docs/en/i/7.4.0?topic=concepts-open-list-information-format) [IBM i Close List](https://www.ibm.com/docs/sl/i/7.4?topic=ssw_ibm_i_74%2Fapis%2Fqgyclst.html)

### F3。オブジェクト

`QSYS/QGYOLOBJ` は名称・ライブラリーを連結した20バイトと種別10バイトを使う。Sourceの選択指定は全状態を含む21バイト、初期の権限制御は長さ28・レベル1、無ソートと無追加キーはそれぞれ0。実機の直接経路では追加キー無しに幅36を観測した。名前・ライブラリー・種別は0・10・20から各10バイト、行状態30、追加キー数32。Sourceの `ObjectList::getObjects` は種別先頭の `*` を外して `ObjectDescription` を構成する。初回のJava検証はSourceを `*PGM` と誤認し、型の比較で停止した。原典確認後の高位APIは `PGM`、直接経路は `*PGM` として両方を反復確認した。[IBM i Open List of Objects](https://www.ibm.com/docs/en/i/7.5.0?topic=q-open-list-objects-qgyolobj)

### F4。ユーザープロファイル

ACSの `UserList::load` は移行元の `QSYRAUTU` から独立した `QSYS/QGYOLAUS` を使う。Sourceの `AUTU0150` はプロファイル0、区分10、グループにメンバーがいるか11、説明12から50バイト。Sourceのグループ名取得は `User` の属性取得へ進む。直接経路では、説明とグループ情報を同じレコードで提供する `AUTU0250` を利用でき、幅228だった。グループ件数は64、配列は68から10バイトずつ最大16。実測対象は自分の1プロファイルでグループ件数0だった。複数グループは配列として保持し、配列内順位を別の意味へ推測しない。選択は `*ALL`、`*USER`、`*GROUP`、`*MEMBER`、任意の対象名は最後の10バイト。`*MEMBER` は明示グループまたは `*NOGROUP` を要求し、他の条件は `*NONE` を使う。移行元 `startingUser` の語彙は新しい対象名と位置の契約へ整理する。[IBM i Open List of Authorized Users](https://www.ibm.com/docs/en/i/7.6.0?topic=q-open-list-authorized-users-qgyolaus) [IBM i Retrieve Authorized Users](https://www.ibm.com/docs/en/i/7.6.0?topic=q-retrieve-authorized-users-qsyrautu)

### F5。ジョブ

ACS `JobList::load` は `QSYS/QGYOLJOB` の `OLJB0200` と `OLJS0200` を使う。基本情報に追加キー無しの直接経路で、定義情報4、選択108、レコード幅60だった。行は名称0、ユーザー10、番号20から6桁、内部ID26から16、状態42、種別52、サブタイプ53、情報状態56。情報状態Lは取得できなかった行を意味し、状態・種別を空白の正常値と同一視しない。初回の `*CURRENT` 条件はどちらの経路も1件に絞れず、直接経路は明細取得前に閉鎖した。明示された同じ会話の `QUSRJOBI JOBI0100` でジョブの3項目を得て指定すると、2経路2反復で各1件が完全一致した。直接経路は閉鎖の前後で同会話の身元も比較した。[IBM i Open List of Jobs](https://www.ibm.com/docs/en/i/7.5.0?topic=q-open-list-jobs-qgyoljob)

### F6。実機試験の範囲

ACS同梱の高位APIと同じバイナリの直接 `ProgramCall` で、既知の標準プログラム、自分のプロファイル、同じ呼出しジョブ、標準QGYプログラムの2ページ、対象が存在しないオブジェクトをそれぞれ二つの新規JVMで確認した。直接経路は先頭1と2を別々に各1件、同じ4バイトハンドル、異なる項目と次の位置を検査した。空一覧は合計0でも幅36、閉鎖の応答と閉鎖後拒否を確認した。実機値、ハンドル、認証情報、生応答は保存していない。格納した証跡には固定数値、件数、フラグ、制御結果だけを含める。構築エラーや容量超過、途中通信切断、非空グループ配列、macOS、Rustからの実機動作はこの実測では未確認である。`verification/acs-source-lists.json`

### F7。Rust境界への申し送り

ACS同梱の `ProgramParameter` と `ErrorCodeParameter` もCFRで直読した。`ProgramParameter::getUsage` は出力長0を入力側にする。Sourceの長さ0の受信変数は、Rust `Parameter::input` の0バイト入力と数値の長さ0で表現できる。NULL用の別usageを使う根拠は無い。`ErrorCodeParameter()` は入力32ビット0と出力容量8で、診断をプログラム呼出しの結果として得る。既存の `CommandClient::start`、`OperationGuard::execute`、`ProgramLimits` と `CallReply::output` に絶対期限、会話の所有、物理出力の予算と引数番号の対応がある。`OperationGuard` を範囲全体で保持すれば、待機中のfuture破棄でも所有元を空にし、同じソケットを再利用しない。`call_program` の繰り返しだけでは所有を各呼出し間で戻すため、この全体の寿命は維持できない。`crates/hostserver/src/{client/command.rs,program/mod.rs,program/wire.rs}`

### F8。APIのエラー引数

設計レビューR1を受け、標準オブジェクト一覧の開設、状態、ページ、閉鎖の4個別応答について `ErrorCodeParameter` を確認した。2つの新規JVMで、各成功の応答は8バイトで先頭二つの32ビット値はいずれも0だった。閉鎖後の状態取得では出力引数無しで `GUI0001` が返った。Programの返却成功とAPIのエラー領域をそれぞれ検査する。診断本文や環境情報は保持していない。`verification/acs-error-code-shapes.json`

## 設計への回答

- Q1・Q3はF1・F3〜F5。3つの型で個別デコードし、QGY一覧の取得と閉鎖を共有する。
- Q2・Q4はF2・F6。レコード幅と位置を照合し、空結果でも一覧を閉じる。`*CURRENT` という文字だけで自分のジョブを判定せず、会話の実測値で対象を特定する。
- Q5はF7。既存Programの同期・非同期の所有と診断を共有し、問い合わせ全体の予算と閉鎖結果を設計する。

## 実装アンカー

| 対象 | アンカー |
|---|---|
| 一覧情報と3形式の純粋な型 | `crates/hostserver/src/lists/` を作成。`program/names.rs` と `program/values.rs` の所有・変換、F2〜F5 |
| 要求引数、出力選択、closeと期限 | `crates/hostserver/src/client/command.rs` と `client/command/lists.rs`。F1・F2・F7 |
| 固定対向と実機の記録 | `crates/hostserver/tests/` とexamples、`scripts/`。`docs/reference/native-hostserver-program.md` の実機の入口とF6 |
| 後続スプール一覧 | `20261116-native-hostserver` のarchitectureとtasks、IBM iのQGYOLSPL。取得結果の型と共通の一覧寿命 |
