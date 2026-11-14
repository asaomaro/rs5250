# 調査: EBCDICとCCSIDテキスト

## 調査の問い
- Q1: 公開面・表・alias・不正入力・文字単位は何か
- Q2: 表の一次資料とライセンス、ACSとの差異は何か
- Q3: Nodeなしに全機能を検証できるか。補助文字と非整形式UTF16をどう区別するか

## 判明した事実
- F1: 原版 `packages/ebcdic/src/codec.ts::codecForCcsid` はSBCS37/273/290/1027、混在930/939/1399、alias931/5035→939、5026→930。返すccsidもalias先。`pure-dbcs.ts::pureDbcsCodecForCcsid` は16684/300。Codecのbyte/pair APIと文字列APIは別
- F2: `codec.ts::SbcsCodec.encode` はUTF16 unitごとにencode、混在/純DBCSはcode pointごと。補助文字が未対応なら置換数が2対1になる。混在encodeはSBCS優先、連続DBCSをSO/SIでまとめ、置換時はSI後3F。純DBCS置換はFEFE
- F3: `codec.ts::DbcsCodec.decode` は呼出しごとSBCS開始、pair先頭のSO/SIを重複可で解釈、pair後半はdata、末尾1byteを切捨て。純DBCSは固定2byte、odd tail切捨て。未登録pairはFFFD
- F4: **原版の情報損失を確認**。1399 DBCS表の303件は補助文字だが `codec.ts::DbcsCodec.decode` / `pure-dbcs.ts::PureDbcsCodec.decode` のString.fromCharCodeが下位16bitへ切詰める。原版pure関数でB342→pair API U+2000B、文字列unit000B、B346→U+20089/unit0089、B348→U+200A2/unit00A2。encodeは完全な補助文字を置換0で返す。独立UCM集計も303件
- F5: ACS原典をrootがscratchで直読: `CodePage::loadConverter/db2uni`、`Converter3252::convDB2UNI`、`HODByteToCharConverter::convertAll`、`ByteToCharDBCS_EBCDIC::convert`、`ByteToCharCp1399JIS2004::getUnicode`。CodePageの1399/JIS2004有効時は別表を選び、db2uni false/trueで下位/上位surrogateを返す。自作JavaのCodePagePairProbeでB342=(D840,DC0B)、B346=(D840,DC89)を確認。別経路JisCodecProbeのconvertAllおよびconvert+flushでも同じ完全な対を確認。JIS2004無効時の同pairは代替表示、raw Cp1399ではFFFD。さらに原版表から抽出した303件すべてについて独立したSupplementaryProbeを実行し、CodePage経路303/303・JIS2004 converter経路303/303が元表の完全code pointと一致した。これはhost接続やGUI既定設定全体の測定ではない
- F6: 原版 `ccsid300.ts` のdecode5/encode10差分を原典JTOpen本体ConvTable300で確認（[原文](https://raw.githubusercontent.com/IBM/JTOpen/main/src/main/java/com/ibm/as400/access/ConvTable300.java)）。300は16684ベースへ差分を適用する。ACS CodePagePairProbeの930/939では4260→FF0D、426A→FFE4、43A1→FF5E、444A→2015、447C→2225を各設定で再確認。raw Cp930 converter単体はこの全補正を持たず、CodePageを飛ばしてACS端末全体の結果と呼べない
- F7: ACS raw ByteToCharDBCS_EBCDICは重複SO/SIや未完pairのflushで例外を持つ。原版pure codecの寛容な入力と同じではない。自作ShiftProbeのconvertAllでも[SO,SO,41,41,SI]/[SI]/[SO,41]はInternalError、原版pure decodeはそれぞれ[03B1]/空/空を返した。実画面parserの受理/回復全体は未検証。本workの合成pure codec互換をACS端末状態機械のparityと呼ばない
- F8: `tools/gen-tables/ucm` の5ファイルが表の入力。rootがgenerator/emit-sbcs/emit-statefulを直読: decode flag0/3、encode0/1、2は採らず、同一keyは元順序で後勝ち。1399は22321単一CP entryと未対応25行。原版で捨てた合成行を黙って対応済みにしない。原文[ICU mapping](https://raw.githubusercontent.com/unicode-org/icu-data/main/charset/data/ucm/ibm-1399_P110-2003.ucm)でもsupplementaryを含むことを確認
- F9: 表のdecode/encode数は37/273各256/352、930/939 SBCS各256/226、1399 SBCS256/227、930/939 DBCS各11635/11680、1399 DBCS22077/22083。型は `table-types.ts`。root独立Python解析で5 UCMの全decode/encode mapを原版codec.tableと比較し、930/939の既知5差分を適用した上で全一致を確認した（1399 skipped25）。数値表はUnicodeデータ、元LICENSEを同梱する。rootがローカルLICENSEと[Unicode License V3](https://www.unicode.org/license.txt)を直読し通知保持条件を確認。IBM/JTOpenの表現は写さない
- F10: `katakana.ts` は930/939 SBCSだけを参照しbyte&255。isKatakanaCcsidは930/5026だけ。290入力拒否8字は完全な文字列一致。rootがCodePage::isValidCharを直読しicodepage290の分岐を確認。ACSはAPLキーボード時の角括弧/ハットの例外も持つ。原版pure関数は8字集合だけであり、キーボード設定の適用は呼出し側の責務。catalog13項目は全対応集合とは別
- F11: `ccsid-text.ts` はUTF8(1208)、819、UTF16BE(1200/13488/17584)、LE(1202/13490)、ShiftJIS(932/943)。ShiftJISはdecode専用。OEM850/437/1252/5348は独自表。TextDecoderはfatal。原版の合成実行で819 byte80→20AC/85→2026、UTF16対応BOM除去、943の8160→FF5E。root再観測はNode v26.13.1/ICU78.3で全819 byteがOEM1252全256と一致。UTF16BEのopposite BOM FF FEはendianを切替えずFFFEを残し、未完surrogateとodd byteはTypeErrorを返した。819は単純Latin1で代替できない（[WHATWG encoding](https://encoding.spec.whatwg.org/#names-and-labels)）。不正入力error messageのengine依存と意味の失敗分類を分ける
- F12: `ccsid-text.ts::normalizeNel` はEBCDIC復号後だけNEL数>LF数ならNELをLFへ置換。同数は残す。encode newline=nelはEBCDICだけLF→NEL。UTF8 encodeは孤立surrogateをFFFDへ変換し置換数0、UTF16 encodeは生unitを保持し0、OEM/819はunitごと1A置換
- F13: OEMは原版 `oem-tables.ts` と [CP850](https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/PC/CP850.TXT) / [CP437](https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/PC/CP437.TXT) / [CP1252](https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/WINDOWS/CP1252.TXT) をrootが確認。原版decodeOemの全byteを実行して一次表と比較: CP437/850は256/256一致、1252は定義済み251/251一致、未定義の81/8D/8F/90/9Dは同値controlを保持。最初にOEM_TABLESを全256表と誤認したscratch assertは128HIGH表の実構造へ訂正し、decodeOemから正しく採取して再検証した
- F14: Rust encoding_rsの[公式API](https://docs.rs/encoding_rs/latest/encoding_rs/)はWHATWG変換、UTF16出力、strictな無置換decodeを持つ。cargo search実行でも0.8.44を確認。ShiftJISをOS外部iconvやNodeに依存させず提供できる候補。cargo infoでも0.8.44を取得してsrc/lib.rsのdecode_without_bom_handling_and_without_replacementを直読した。default featureはallocだけ、Rust最低1.88。COPYRIGHTとmanifestは(Apache-2.0 OR MIT) AND BSD-3-Clause（WHATWG由来data）と記す。配布時に依存通知も維持する。実際の原版全pairとの差分は実装時試験で判定する

- F15: rootの独立scratch Rust/Node比較で、TextDecoder shift_jis（Node26.13.1/ICU78.3）とencoding_rs0.8.44 strictの全65536pairを実行。rawは64016一致/1520差。原版は制御文字1A→1C、1C→7F、7F→1A、独立byte80をfatalとする。Rustの復号後に同3制御を補正しU+0080をInvalidと扱うprototypeでは65536/65536一致（0差）。さらにseed5252で4096列（偶数caseは任意byte、奇数caseは原版で1文字になる有効pairの連結、長さは0〜32要素）を比較して差0。これは読み取り専用ShiftJISの原版ICU契約へのadapterであり、無補正WHATWG同一という仮説を棄却する。scratch初回offlineはcore_detect未取得で失敗し、依存取得後に上記比較を実行した。製品/原版は未変更

## 影響範囲
新規ebcdic crateと表/合成契約、reference専用oracle、root README、親T9の記録。既存server/desktop起動やUI、実hostを変更しない。

## 実現性 / リスク
原版の補助文字切詰めへ合わせると情報損失が継続する。ACS JIS2004/表の正しいcode pointに寄せる差を明示する必要がある。全ACS表をコピーせず、ライセンス付きUnicodeデータを使う。raw converterとCodePageの補正を混同しない。UTF16入力は生unitを保持できるAPIが必要。

## 実装アンカー
- A1: 原版 `packages/ebcdic/src/codec.ts`、`table-types.ts`、`tables/`、`tools/gen-tables/{src,ucm}` — 変換表/lookup/混在処理
- A2: 原版 `pure-dbcs.ts`、`ccsid300.ts` — 16684/300、差分と固定pair
- A3: 原版 `katakana.ts`、`ccsid-catalog.ts`、`catalog.ts` — 狭い入口、候補13件
- A4: 原版 `ccsid-text.ts`、`oem-tables.ts` — テキスト/UTF/改行/代替
- A5: 新規 `contracts/ebcdic/` と `reference/ebcdic-oracle/` — 原版pure関数でbyte/pair/encode/異常を採取。既存reference/base-oracleは出所/新規出力先の慣例として読む
- A6: `Cargo.toml`、新規 `crates/ebcdic`、既存baseのcontract試験と両OS検証手順 — workspaceとNodeなし試験

## 実装時の注意
ACS/原典成果物はscratchだけ。合成観測の数値・方法だけを持ち帰る。表生成は通常buildにNodeを要求しない。表のencode方向をdecodeの逆引きから発明しない。aliasとcatalogを一緒にして対応数を誤らない。

## designへの申し送り
303件の補助文字を保存する仕様を明示し、原版との差をfixtureで隠さない。寛容なpure decodeの範囲、rawUTF16入力とUnicode出力を分ける。CCSIDテキストも省かずShiftJIS strict decodeと819の実挙動を検証する。parentT9にはbase残り/SCSを残す。
