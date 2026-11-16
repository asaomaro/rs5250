# 決定記録

## D1: 親T9のEBCDIC領域をfull workで先行する
- 背景: 公開契約の整理を完了し、端末/SCS/hostserverが共通で使う文字変換が必要となった
- 決定: 原版ebcdic全体を調査し、ACS原典・表の出所・文字表現を確認してから設計する。base残りとSCSは親T9へ保持する
- 理由 / 代替案: 機能ごとに変換表を複製せず、共通の原版契約で後続を支えるため
- 影響: T9全体は未完了。中間pushせずタスク別コミットと自律継続を守る

## D2: 補助文字切詰めを移植せず、表とACSの情報を保持する
- 背景: research F4/F5で原版の303件の切詰めとACS JIS2004の完全なsurrogate対を別経路で確認した
- 決定: RustのDBCS文字列復号は完全なcode pointをUTF16へ展開する。原版の誤出力はfixtureから消さず、303件を明示的な差分として検証する
- 理由 / 代替案: 原版の情報損失を仕様として保存しない。ACS原典/実行結果が既存実装より上位である。旧baseのVec<u16>も入力表現を維持する用途であり、DBCS decode時の切詰めの根拠にはならない
- 影響: 後続の端末/SCS/ホスト利用は正しい補助文字を得る。ACS全設定/実機parityをこの合成probeだけで合格とはしない

## D3: 文字列はUTF16 unitを入口/出口とし、表はcode pointを保持する
- 背景: 原版SBCSとDBCSでencodeの文字単位が異なり、孤立surrogateの意味も異なる
- 決定: 共通encode/decodeの公開文字表現はVec<u16>/sliceとし、pair lookupのu32と分ける。DBCS decodeはu32を完全なUTF16へ展開する
- 理由 / 代替案: &strだけでは孤立unitを入力できず、lossy修復は置換数やUTF16保存を変える。baseの既存UTF16出力とも結合できる
- 影響: TS API互換をRust型で自称しない。JSON/wire層への結合は親T13で設計する

## D4: 両OS最終検証はtest工程で消化する
- 背景: T6は既存検証の実行と結果記録だけで、独立した製品差分を持たない
- 決定: codingはT1〜T5の点検とcommit後に承認でき、T6はtest工程で完了する
- 理由 / 代替案: 実装と最終受け入れ検証を混同せず、同じ試験を形だけ重複実行しないため
- 影響: T6未チェックをcoding中断とみなさず、test通過前のdeliverは行わない

## D5: 対抗レビューで819表の再生成入力を明示する
- 背景: 設計対抗レビューround1でshould1件。source-rootだけではTextDecoderの環境依存819表の採取経路が定まらなかった
- 決定: oracle snapshotを先に採り、Python生成器の第2引数としてfixtures.jsonを渡す。819の全byteとschema/commit/src-dist SHA/Node/ICUの対応を検証し、入力JSON hashとruntimeをmetadataへ残す
- 理由 / 代替案: 純Latin1や別環境の推測で819表を作り直さないため。UCM/OEMの独立生成と819観測の依存を区別する
- 影響: T1生成器CLIとREADMEを同期する。内部doccheck指摘0件と、原版照合を含む対抗レビュー1件を別に記録する
- 再点検: 対抗レビューround2は0件。内部doccheck design round1/2も各0件

## D6: ShiftJISの原版ICU差を全pair実測に従って補正する
- 背景: F15でencoding_rsを無補正に使うと1520/65536pairが原版と異なることを確認した
- 決定: T4でstrict無置換decode後にU+0080を拒否し、001A→001C、001C→007F、007F→001Aの3制御を原版へ補正する。singlebyte/fullpair/複数文字列の契約を比較する
- 理由 / 代替案: 読み取り専用の932/943を黙ってWHATWGの別結果へ変更しない。補正prototypeは全65536pair一致。設計のencoding_rs候補を原版試験で判定する方針に沿った具体化で、API/対象範囲/依存は変えない
- 影響: T1は原版の未補正実測をそのまま採取する。T4の意味的失敗分類とこの補正を検証し、外部のencoding_rs全体を変更しない

## D7: T4の共有エラー定義を対象アンカーへ補う
- 背景: T4のInvalidText/DecodeOnlyを統一したCodecErrorへ追加するには、T2/T3で定義したcodec.rsも変更する必要がある。元のT4対象リストはそのファイルを欠いていた
- 決定: T4対象にcodec.rsを追加し、他タスクと並行せず直列で実装する。unplanned_lookupsを1件と記録する
- 理由 / 代替案: テキストだけ別のエラー型へ分裂させず、設計の統一エラーを維持するため
- 影響: 対象の補正のみでAC/依存/機能範囲は変えない。coding承認時の累計は現時点で1

## D8: 旧Node互換の採用判断を新規ユーザー方針で置き換える
- 背景: 2026-11-15ユーザー指示で、旧Node版互換・本体内移行は不要、新規利用者向けでよいと確定した
- 決定: 本workの旧公開API/JS型/保存形式/旧Vue bootstrapへの一致を要求した判断は撤回する。最新native仕様と検証は `20261115-native-fresh-install` のdesign/decisions/task-resultsを参照する
- 理由 / 代替案: 最新のユーザー方針が過去判断に優先する。ACS/実機のwire・文字変換・印字と安全の事実は維持するが、旧表現を受理するadapterや自動移行を本体へ残す根拠にはしない
- 影響: ここまでの検証件数と観測は当時の履歴として残す。現行API/通常試験/GUIの合格をこの旧件数だけで主張しない。必要なconverterは別プログラムであり今回は作らない


## D9: 後続のACS実測に従い原版shift維持の判断を撤回する
- 旧判断: ~~原版pure codecの重複SO/SIの解釈を現行raw変換の採用根拠とする~~
- 証拠/訂正: `20261116-native-hostserver-program/01-pure-program` D3/D5/T6で実ACS同梱jt400のscalar/shiftとHOD2経路を2fresh JVM反復。SB modeのSIはliteral、DB modeのSOはpairdata、mixed930/939のEuroは有効だった。HODの表示置換/stream例外とhostserver raw値を同一にしない
- 現行: 共有Codec ownerで有効scalarとmode解釈を訂正し、通常の未知値可視化とprogram strict拒否を区別する。ACS/HODが捨てた表示情報へ合わせてrawを失わない。ここまでの件数/歴史的観測は書き換えず、現行成功の証拠は後続workへ辿る
