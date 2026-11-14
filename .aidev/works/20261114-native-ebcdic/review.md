# レビュー記録

## タスク点検ログ
- T1 round1: 独立点検0件。元実装pure観測（64指紋、9 codec、DBCS327680pair、ShiftJIS131072pair、encodeCP91444、text decode999/encode1539、303補助文字の旧/修正）と26bin/metadata/Unicode通知を確認。作者2snapshotのbyte一致、11入力変異/不正JSON/UCM/TS/既存・原版内拒否が成功。rootも新規snapshotへ再採取・再生成しbaseline全byte一致、全hash/layout/昇順unique/5UCM全map/通知一致を独立確認。ACS303件2経路の数値証拠と自作probeを保存。未計画探索0
- T2 round1: 独立点検0件。SBCS4種類全byte/encode、混在3種類全196608pair/encode/shift/孤立UTF16、canonical aliasと未知拒否、1399補助文字303件の完全対を契約4試験で確認。fmt/clippy警告0。補助文字をu16へ切詰める変異で303試験失敗、復旧後4成功。runtime依存0、crateのcode/data licenseをApache-2.0 AND Unicode-3.0として通知を保持。未計画探索0
- T3 round1: 独立点検0件。純DBCS全131072pairのAPI/文字列、encode44166CPと不完全入力、303×pure2、共有表非破壊、factory、katakana全byte/完全一致、catalog13を追加して契約10試験成功。作者の重要変異6種を全検出し復旧後fmt/test/clippy・catalog単独compile成功、rootも10試験/clippyを実行。未計画探索0
- T4 round1: 独立点検0件。OEM/819・UTF・ShiftJIS・改行・意味的エラーを追加し契約15試験成功（text999decode/1539encode、全singlebyte、Shift131072pair、補助文字303）。fmt/clippy成功。ICU制御補正欠落、NEL tie、UTF16 fatal無効化の3変異を検出して復旧後15成功。D6でShiftJIS差を明示し、D7で共有エラー定義の対象漏れを補正（unplanned_lookups累計1）
- [nit][conv:-] T5 round1: UCMのencode独立表という説明を全表へ広げていた / 対応: UCM方向flagとOEM/819 first-byte逆表を明確に分けた。rootも「型検査」を実際の「合成検証」へ訂正
- T5 round2: 独立点検0件。再採取/819入力/表通知/303修正/ICU差と未確認を資料化し、親T9-2をOS最終確認待ちとして同期
