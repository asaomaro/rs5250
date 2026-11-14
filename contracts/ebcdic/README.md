# EBCDICとCCSIDの契約

`fixtures.json` は原版のpure関数と数値表を採取した言語非依存baselineです。文字列はUTF16 unit配列で保持し、孤立surrogateも入力できます。通常のRust build/testはこのファイルと生成済みbinaryを直接読み、Nodeや参照環境を起動しません。

```sh
cargo test -p ts5250-ebcdic --offline --locked
```

| 節 | 保存した範囲 |
|---|---|
| tables / oem_tables | 5 UCM表の両方向、OEM全byteとfirst-byte逆表 |
| codecs / factory_results | canonical9 codec、factory28例、DBCS327680pair、encode91444CP、shift/odd tail/生UTF16と代替 |
| supplementary_differences | 元実装で切詰められる303件の旧出力と完全な対。1399/16684/300別に保持 |
| katakana / catalog | 2表全byte、8字の完全一致、13候補と表示名 |
| text | 全singlebyte、999decode/1539encode、UTF/BOM/fatal/NEL、ShiftJIS131072pair |

全byte/pairの合成検証と、実機やACS全設定のparityを分けて扱います。[互換範囲](../../docs/reference/ebcdic-compatibility.md)に情報損失修正・ICU差・未確認を記録しています。

## 参照環境で再採取する

旧Node/ICUと原版の依存・compiled distを使う明示的な参照手順です。出力先は各回未作成、親directoryは既存、原版の外へ限定します。既存先への上書きは拒否します。

```sh
node reference/ebcdic-oracle/generate.mjs ../ts5250 /tmp/ts5250-ebcdic-oracle-a
node reference/ebcdic-oracle/generate.mjs ../ts5250 /tmp/ts5250-ebcdic-oracle-b
cmp /tmp/ts5250-ebcdic-oracle-a/fixtures.json /tmp/ts5250-ebcdic-oracle-b/fixtures.json
python3 scripts/generate-ebcdic-tables.py ../ts5250 /tmp/ts5250-ebcdic-oracle-a/fixtures.json /tmp/ts5250-ebcdic-data-a
python3 scripts/generate-ebcdic-tables.py ../ts5250 /tmp/ts5250-ebcdic-oracle-b/fixtures.json /tmp/ts5250-ebcdic-data-b
diff -rq /tmp/ts5250-ebcdic-data-a /tmp/ts5250-ebcdic-data-b
```

oracleが64個のsrc/dist/declaration/package指紋と原版commit、Node/ICU版を保存します。Python生成器はUCMを独立解析し、方向flagと後勝ちを再現します。OEM数値も原版TSと独立照合します。819表は明示したoracleの全256byte観測を入力し、schema/commit/全指紋/NodeICU/値の形を検査します。metadataには入力JSONのhash、generator hash、UCMのskipped25行、各assetの形・長さ・hashを保持します。

完成したsnapshot同士・baselineとの差分・出所・通知を確認してから、fixtures.jsonと `crates/ebcdic/src/data/` の26bin＋metadataを一組で反映します。再生成時はファイル集合も照合してください。通常ビルドにはこのPython手順も不要です。

binaryはSBCS decodeが256×u16 LE、他mapが昇順uniqueなkey/value各u32 LEの8byte recordです。lookupはLEを明示して読みます。UCMのencodeは独立した方向flagから生成します。OEM/819のencodeは原版どおりdecode表からfirst-byte優先の逆表を作ります。数値表のUnicode通知は `licenses/Unicode-3.0.txt` とmetadataから辿れます。
