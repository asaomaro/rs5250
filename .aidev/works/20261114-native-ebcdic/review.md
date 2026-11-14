# レビュー記録

## タスク点検ログ
- T1 round1: 独立点検0件。元実装pure観測（64指紋、9 codec、DBCS327680pair、ShiftJIS131072pair、encodeCP91444、text decode999/encode1539、303補助文字の旧/修正）と26bin/metadata/Unicode通知を確認。作者2snapshotのbyte一致、11入力変異/不正JSON/UCM/TS/既存・原版内拒否が成功。rootも新規snapshotへ再採取・再生成しbaseline全byte一致、全hash/layout/昇順unique/5UCM全map/通知一致を独立確認。ACS303件2経路の数値証拠と自作probeを保存。未計画探索0
- T2 round1: 独立点検0件。SBCS4種類全byte/encode、混在3種類全196608pair/encode/shift/孤立UTF16、canonical aliasと未知拒否、1399補助文字303件の完全対を契約4試験で確認。fmt/clippy警告0。補助文字をu16へ切詰める変異で303試験失敗、復旧後4成功。runtime依存0、crateのcode/data licenseをApache-2.0 AND Unicode-3.0として通知を保持。未計画探索0
- T3 round1: 独立点検0件。純DBCS全131072pairのAPI/文字列、encode44166CPと不完全入力、303×pure2、共有表非破壊、factory、katakana全byte/完全一致、catalog13を追加して契約10試験成功。作者の重要変異6種を全検出し復旧後fmt/test/clippy・catalog単独compile成功、rootも10試験/clippyを実行。未計画探索0
- T4 round1: 独立点検0件。OEM/819・UTF・ShiftJIS・改行・意味的エラーを追加し契約15試験成功（text999decode/1539encode、全singlebyte、Shift131072pair、補助文字303）。fmt/clippy成功。ICU制御補正欠落、NEL tie、UTF16 fatal無効化の3変異を検出して復旧後15成功。D6でShiftJIS差を明示し、D7で共有エラー定義の対象漏れを補正（unplanned_lookups累計1）
- [nit][conv:-] T5 round1: UCMのencode独立表という説明を全表へ広げていた / 対応: UCM方向flagとOEM/819 first-byte逆表を明確に分けた。rootも「型検査」を実際の「合成検証」へ訂正
- T5 round2: 独立点検0件。再採取/819入力/表通知/303修正/ICU差と未確認を資料化し、親T9-2をOS最終確認待ちとして同期

## ラウンド1: 全体review
- 要件適合: coverage AC6/6、design6/6、tasks6/6、gap0。全byte/pair・encode・text境界・両OS結果をACごとに照合し充足。純粋変換を実端末の成功へ拡張しない
- 価値適合: 後続が共通のNodeなし文字変換を使用でき、原版の情報損失を検出・修正して出所を辿れる。base残り/SCS/提供形態を未完了へ維持
- 正確性/保守性: 独立レビュー0件。rootもLE/方向差/局所300補正/UTF16文字単位/NEL/ICU補正/エラーの意味を確認。生成と試験の観測経路を区別し再現手順を提供
- 規約適合: 原典をrootが直読・別経路実測、独占物の表現をコピーせず通知を保持。純粋crate、参照Node隔離、秘密非混入、タスク別commitとOS確認を実施
- must0 / should0 / nit0。タスク点検の解消済みnitは再計上しない。大きい差分と特殊な互換判断があるためwalkthroughを作成

## 人間レビューと公開
未実施。ユーザー指示で中間pushせずローカル履歴を保持し、次の未完了領域へ続ける。
