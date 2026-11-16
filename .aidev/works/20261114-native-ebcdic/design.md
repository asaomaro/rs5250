# 仕様: EBCDICとCCSID変換

## 概要
新規 `ts5250-ebcdic` を独立した純粋crateとして追加する。変換表を持つcodecと、表を参照しないcatalogを分ける。原版pure APIの意味を移植し、DBCS補助文字の切詰めだけはresearch F4/F5・D2に従って修正する。

## 設計方針
I/Oを持たず、TS型のバイナリ互換を約束しない。原版の数値表・合成結果からRust実装を検査し、ACSの表現は写さない。既存層の入出力所有・認可・プロセス寿命を変えない単一pure領域なので別architecture工程は挟まない。

## 対象範囲
新規crates/ebcdic、contracts/ebcdic、reference/ebcdic-oracle、Pythonの表生成器、Unicode通知、workspace/README/親T9記録。base残り/SCSは別領域として未完了を維持する。

## 依拠する既存の事実
- research F1〜F3/A1,A2: 公開CCSID、alias、byte/pair API、SBCS優先とSO/SI、末尾切捨てのpure契約
- F4〜F7: 補助文字303件とACS2経路の対、300補正、raw converterとCodePageの差。ACS端末全体の受理parityは未確認
- F8,F9/A1: UCMの方向flag/後勝ち/未対応25行と表規模、Unicode通知保持
- F10/A3: narrow入口、13catalog、katakana完全一致8字、APL例外は呼出し側
- F11〜F14/A4: TextDecoderのfatal/BOM、819の実結果、ShiftJIS decode専用、NEL優勢、OEM、encoding_rs候補

## インターフェース / データ構造
### crateと表
`crates/ebcdic` はbaseやserver/desktopへ依存しない。normal dependencyはencoding_rs 0.8.44（ShiftJIS strict decode用、default featuresは必要範囲で確定）、serde_jsonはdevのみ。新規標準I/Oやログは持たない。

表は `crates/ebcdic/src/data/` の数値binaryへ保存し、対応metadataに入力相対path/SHA256/規模/スキップを記す。各SBCS decodeは256個のu16 LE、encodeとDBCS両方向はkey/value各u32 LEの8byte record、key昇順で重複を解消する。lookupはbyte境界を検査してlittle endianで読む（alignment/host endianに依存しない）。decode/encodeの表をそれぞれ保持し、逆引きで方向を発明しない。

`scripts/generate-ebcdic-tables.py <source-root> <oracle-fixtures.json> <NEW output-dir>` は原版UCMとOEMの数値データから再生成する参照用Python入口。既存先と原版内出力を拒否し、通常build/testから呼ばない。先にoracleを新規snapshotへ採取し、そのfixtures.jsonを明示入力する。819表だけはこのsnapshotのTextDecoder全256byte観測を使う。生成器はschema、原版commit、対応src/distのSHA256がsource-rootの実物と一致し、Node/ICU versionが空でなく、819観測が全256byte揃うことを検査してから生成する。metadataには入力JSON全体のSHA256とそのNode/ICU versionを保持する。Latin1/別環境の結果で補完しない。UCM/OEMの独立した数値生成と、この819観測入力の依存を区別する。UCMはflag0/3と0/1、元順序の後勝ちを再現し、25合成行は未対応としてmetadataへ残す。Unicode License V3を `licenses/Unicode-3.0.txt` に保持し表の通知から参照する。

### 文字とcodec
`Encoded { bytes: Vec<u8>, substituted: usize }`、`Codec`（SBCS/Mixed/Pureの閉じた種別）を提供する。`codec_for_ccsid(u32)` と `pure_dbcs_codec_for_ccsid(u32)` は `Result<Codec, CodecError>`。aliasは原版どおりcanonical ccsidを返す。public methodsはccsid/is_dbcs、decode_byte(u8)->u32、decode_dbcs_pair(u8,u8)->Option<u32>、encode_dbcs_char(u32)->Option<u16>、decode(&[u8])->Vec<u16>、encode(&[u16])->Encoded。pair APIは非DBCSでNone、DBCS未知pairはSome(FFFD)。補助文字はu32から正しいUTF16対を展開し、Stringのlossy化を挟まない。

SBCS encodeは各u16を処理、混在/純DBCS encodeは有効なsurrogate対だけcode pointへまとめ、孤立unitもその値のまま1単位としてlookup/置換する。入力の非整形式を黙って修復しない。~~混在decodeは原版のpure契約（重複SO/SI、pair後半はdata、未完末尾切捨て）を維持する。~~ この全shift維持判断は後のACS hostserver実測で撤回した。現行のmode別SO/SIと有効SBCS補正、HOD表示との区別は `20261116-native-hostserver-program/01-pure-program` decisions D3/D5/T6を参照する。HOD terminal parser全体の受理仕様とは引き続き区別する。

300は16684と共有し、decode5/encode10の数値差だけをlookup前に適用する。930/939はdecode5補正だけ。元表を変更せず、1399や16684へ補正を漏らさない。303補助文字はD2どおり完全に復号する。

### katakana/catalog
`katakana_char(u8)` / `latin_char(u8)` はu16、`is_katakana_ccsid(Option<u32>)`、`is_katakana_290_invalid_char(&[u16])` は1unit完全一致だけ。catalogは13項目の静的descriptorとlabel関数、LineEnding enumを持ち、codec/tableを参照しないmoduleに置く。Rust版の入口はこのcrate内のmoduleであり、TS import互換やブラウザ移植の完成ではない。

### テキスト
`can_decode_ccsid/can_encode_ccsid/is_ebcdic_ccsid`、`decode_ccsid_text(u32,&[u8])->Result<CcsidText,CodecError>`、`encode_ccsid_text(u32,&[u16],LineEnding)->Result<Encoded,CodecError>`。CcsidText.textはVec<u16>、newlineはenum。エラーはUnsupportedCcsid/DecodeOnly/InvalidTextの意味とmessageを持ち、Node固有TypeError文言をengine非依存の本番契約にしない。

UTF8はstrict decodeで先頭対応BOMだけ除去、encodeは孤立surrogateをFFFDへ変換してsubstituted0。UTF16は指定endianでstrict decode（odd/不正対を拒否、対応BOMだけ除去）、encodeは生unitをそのまま保存。opposite BOMでendianを自動変更しない。819は採取した原版decoderの全256byte表を保持し、逆表はFFFDを除いて最初のbyteを採る。OEM850/437/1252/5348も全256byteの原版表で固定し逆引き優先を検証する。単バイトencodeはu16ごとASCII SUB1Aへ置換する。ShiftJIS932/943はencoding_rsの無置換decodeで不正を拒否し、encodeは明示的にDecodeOnly。

EBCDICだけ復号後のNEL数がLF数より多ければ全NEL→LFとnewline=Nelを返す。同数/少数は保持してLf。EBCDICのencodeだけnewline=NelでLF→NELとする。補助文字を下位16bitへ切詰めた旧結果をNEL集計へ流さない。

## 契約採取と検証
`reference/ebcdic-oracle/generate.mjs <source-root> <NEW output-dir>` は旧Node参照専用、pure関数と表だけを読む。新規先・原版外限定、出所/Node/ICUのバージョンを保存する。UTF16 unit配列で入出力を表し、JSONの非整形式文字列を使わない。表全体、各SBCSの全256byteとencode map、DBCS全pair API、代表的SO/SI/odd/混在/代替、純DBCS、全katakana byte、catalog、全text decoder byte/UTF境界/改行/拒否を保存する。ShiftJISは全65536pairと単byteのfatal受理・結果を照合可能な形で保存する。

原版303件の切詰め出力と正しいtable code pointを両方保存し、差は全303件でD2として明示assertする。他のケースは原版と比較する。ACS証拠は合成pairと数値unit、クラス/メソッド/設定だけの独立資料にし、IBMコード/表は持ち帰らない。

## 振る舞いの詳細 / 異常系
未知CCSID、decode専用保存、fatal decodeをResultで返す。空入力を許可、pairやcontrolの意味をcodec種類ごとに検証する。table不正長/順序/重複/lookup境界を試験で検査し、不正参照を成功へ丸めない。既存serverへ新APIをつながない。

## ドメイン固有の考慮
原版の情報損失とACSとの差をD2で明示する。hostデータや秘密を使わず、実機端末の成功へ拡張しない。表・通知・metadataを一組で更新する。全Node排除と親T9全体の完了は宣言しない。

## 受け入れ基準との対応
- AC1: F1/F2/F8/F9の表・aliasと原版SBCS全byte/encode mapを比較
- AC2: F2〜F7の混在/純DBCS/全pair、原版303差分とACS数値証拠を比較
- AC3: F10〜F14のkatakana/catalog/text fixture、ShiftJIS全pair、UTF16/改行/代替/拒否を比較
- AC4: F5/F6/F8/F9/F13の原典/通知/出所を資料化。raw converterと端末全体の未確認を残す
- AC5: A5の新規snapshot再採取byte一致とA6のRust-only試験をNodeなしPATHでも実行
- AC6: A6の両OS workspace fmt/clippy/test/buildと既存smoke、親T9のpartial進捗を同期
