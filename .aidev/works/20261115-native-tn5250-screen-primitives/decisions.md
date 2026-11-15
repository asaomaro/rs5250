# 決定記録

## D1: 画面の純粋な共有表現と参照処理を次のfull sliceにする

- 背景: 親T10-1のwire workはae12d30でdeliver済みだが画面/Sessionは未移植。原版screen/bufferは可変状態とWDSF等を含むため、同時に全部を移す前に共有表現を確定する必要がある
- 決定: screen/types・attributes・attr-sentinel・search・field-validate・column-separatorを次workとする。既存ユーザー指示のautonomousとNode排除を継続し、共有API/プロトコル意味を変更するためfullを採用する
- 理由 / 代替案: 可変buffer/命令適用/編集を一括で始める案より、独立検証可能な読み取りseamで意味を確定できる。純粋語彙だけで全画面や端末接続が完成したとはしない。charter/backlogはこのrepoに存在しない
- 影響: 先行wire依存をCLIへ記録。実装前にrequirementsの独立点検→researchで原版/ACSの事実を確認し、designを対抗レビューする。親T10へ後で兄弟の完了単位として同期する


## D2: UTF16とScreenViewの検査を共有し、wireの既存予算を変更しない

- 背景: 原版は孤立surrogateのsentinel/UTF16検索offsetを使い、snapshotの全optionalと欠けたcellsも参照helperに入る。既存WireLimitsは通信寿命の契約である
- 決定（撤回、D8）: ~~共有raw modelとimmutable借用ScreenView、独立ScreenLimits/ScreenErrorをscreen領域へ追加する。UTF16/codec/errorは既存所有元を使い、view構築時にモデルの総量/秘匿を検査する~~
- 理由 / 代替案: String化は情報を失い、WireLimits拡張はwireの公開面を無用に変える。全functionに異なる検証を散らさず、viewのborrow中に元snapshotを変更できない構造で費用と安全性を共有する
- 影響: 全20型/117memberの対応表とtyped/JS観測の分類をT1/T2で固定。完全buffer/端末結線は作らない

## D3: ACSが捨てるhidden色は保持し、FFW文字分類は実ACSの観測へ寄せる

- 背景: actual PSのhidden2F/37/3Fは全greenへ色情報を落とす一方、Field5250文字種判定はUnicodeを許容し旧ASCII regexと異なる。各事実は別JVM2runと原典直読で確認した
- 決定: 属性はhostが指定したhidden色を保持する情報保持例外とし、nonDisplayによる文字/raw秘匿は維持する。入力検証はACSのBMP文字分類を共通predicateへ採り、ホスト文字免除/sentinel除去/数値trim/codec等の原版wrapperは段階を分けて維持する
- 理由 / 代替案: hidden色をACSどおりgreenへ潰すとhostの属性を失う。ASCII限定をACSと同じとする旧commentは採用せず、元の拒否は保存し意図した差の新targetを明示する。全keypress/ホスト受理を確認したという意味ではない
- 影響: 元fixtureを都合よく書き換えず、Unicode差の旧結果と新predicate/検証結果を別保存。実機で新文字を入力してhost値を変更する試験は行わない。通常ASCII/型/codec失敗は変えない

## D4: pure helperの結果を完全ACSのキー操作と同一視しない

- 背景: 正常昇順/進行/SOの大量比較は一致したが、逆順tableとDBCS先頭Backtabのactual PS例外は原版helperの計算と異なった。snapshotはDBCSsessionや完全FFT/dispatcher状態を持たない
- 決定: 原版snapshot参照helperの正常・wrap・検索意味を保持し、故意の逆順とactual dispatcher依存の境界は比較manifestで限界を明示する。完全キー操作の採否をこのhelperだけで決めず、後続buffer/Sessionで必要な実状態を持って測定する
- 理由 / 代替案: 構造差を理由にACSの全操作を退けるのでなく、このsliceを参照処理に限定し未測定のdispatcher動作を残す。新たなhost事実を推測して埋めない。自己点検は公開値のJS trimを明示してactual raw kernelと1400件一致を確認した
- 影響: 既知差/未確認をtest/docs/親へ引き継ぐ。既存参照APIを完全Sessionの合格へ読み替えない


## D5: 入力検証はcodecの置換有無を小さなpoint単位で調べる

- 背景: design独立点検round1でUTF16出力予算にcodec byteを混ぜる単位の曖昧さをshould1件指摘された。rootも既存codec実装を再読し置換判定とshift出力の独立性を確認した
- 決定: 検証は元unitのcodepoint slice（1〜2unit）ごとにCodec.encodeし、最大4byteの一時結果からsubstitutedだけを検査する。全encoded列を蓄積しない。UTF16出力予算にbyteを混ぜず、走査はworkへ課金する
- 理由 / 代替案: 返すことも使うことも無い全符号化列の専用budget/大確保は不要。SO/SI状態は置換の成否に影響せず、SBCS/pure/mixedいずれも同じ有無を集計できるという既存Rustの事実に基づく
- 影響: exact/1超過はtext/work予算で試験し、point分割と一括codecの置換一致も独立入力で固定する。doccheck1件を記録後に最小修正しround2へ再提示する


## D6: 構造境界を確定し独立slice内は直列taskで進める

- 背景: ScreenViewの借用/公開model/補助予算の境界と具体signatureが必要でarchitecture工程を実施した。独立点検round1指摘0
- 決定: architectureのResult<Option>位置API、NarrowOptionsのinclusive/逆順空一致、進行index一致、Cellのliteraltrue markerを採用する。shared modelから検証を積み上げる10taskでsubtask分割せず直列に進める
- 理由 / 代替案: model/参照/検証/probeは同じ表現に依存し、このslice内の1つの契約で共同検証する。buffer/Session等は既に別workへ残しており、さらにsubtask層を作る必要はない。各taskを独立試験/点検/local commitで刻める
- 影響: コード差分のないT10はtest工程で消化し、coding承認時に未チェックでよい。各task後のcommit成功を確認し次へ進む。最終test/review/deliverは別gateを維持


## D7: ACS内部例外の投影を数値応答と区別して目標へ残す

- 背景: T1 goal生成をrootが検査し、通常FFT比較に含む8位置のnextがactual range_exceptionであり、全件を単純に1起点数値へ変換できないことを確認した
- 決定: goalにinternal_next_exception_positionsを保存し、pure helperの保持位置への投影とactual APIの例外を明確に分ける。research F4の全一致表現も投影を明記する
- 理由 / 代替案: 例外文字列へ+1を行うと不正なgoalになる。完全dispatcherの結果は未測定なので数値応答へ捏造せず、元のraw観測を保存したまま独立に検査する
- 影響: T1凍結前の目標を訂正し、後続の保存値試験は全navigation goalの型と例外位置8件も検査する。将来Sessionの検証へ未確認を引き継ぐ

## D8: 旧TS型・参照helper互換を目的とする本workを中止する
- 背景: ユーザーは2026-11-15、旧Node互換・本体内移行を不要とし、新規利用者向けでよいと明示した
- 決定: D2の旧型/117member/JS観測面の維持を撤回し、本workを再開しない。未使用screen契約/oracleをnative-fresh-install T5で撤去する
- 理由 / 代替案: ユーザーの新方針が過去互換判断に優先する。ACS属性や入力判定の実測は調査記録として残すが、新native screen仕様は原典を再度開いて設計する
- 影響: T1の過去commitは履歴に残る。後続は新native screen workとし、旧snapshot自動変換/TS型adapterを持ち込まない。親T10は未完了のまま
