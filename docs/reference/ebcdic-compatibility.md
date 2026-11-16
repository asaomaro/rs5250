# 文字コードのnative API

`ts5250-ebcdic`はI/O・設定・ロガーを持たず、runtime依存はありません。文字表の出所は[契約・数値資料](../../contracts/ebcdic/README.md)、今回の確認範囲は[fresh-install T2](../../.aidev/works/20261115-native-fresh-install/task-results.md)にあります。

| 入口 | 表現・対応 |
|---|---|
| `codec_for_ccsid` | SBCS37/273/290/1027、混在930/939/1399、alias931/5035→939、5026→930 |
| `pure_dbcs_codec_for_ccsid` | 16684/300。300の固有mapping差分を保持 |
| `Codec::decode/encode` | protocol用のraw UTF16。補助文字を切り詰めず、unmappableは一scalar一置換。不正unitは各一置換 |
| `strict::StrictCodec` | caller sliceへcount/emit。UTF8/UTF16/SBCS/mixed/pure DBCS、BOM/NEL保持、無置換/Unicode往復/全検査後書込み |
| `decode_ccsid_text` | `CcsidText { text: String, newline: LineEnding }`を返す保存用API |
| `encode_ccsid_text` | `&str`を受け、`Encoded { bytes, substituted }`を返す |
| catalog / katakana | 候補一覧と実codec能力は別。SBCS読替え・290の拒否文字判定を提供 |

保存用textは通常EBCDIC、819、OEM850/437/1252/5348、UTF8、指定endianのUTF16別名、IBM932/943を扱います。819はbyteとU+0000〜00FFのidentityです。932/943は別々のIBM UCM数値表で読み書きでき、singlebyteを先に調べ、不完全・未定義byte列は`InvalidText`で拒否します。encode未定義scalarはUCMのFCFCへ置換しcountを増やします。

UTF decodeは不正を拒否し、対応するBOMだけを除去します。反対向きBOMによるendian自動判別やlossy補修はしません。EBCDICだけはNELがLFより多い場合に改行をLFへ正規化し、書戻し時に`LineEnding::Nel`を選べます。保存用APIに旧UTF16配列受付はありません。

```sh
cargo test -p ts5250-ebcdic --all-targets --offline --locked
cargo clippy -p ts5250-ebcdic --all-targets --offline --locked -- -D warnings
```

fresh-install T2時点ではLinux/Windows各13試験が成功しました。819/932/943の全single/pairと有効BMPを数値目標へ照合し、943は実ICUとのdecode差0、encodeのICU空出力66例をnativeでは明示置換する方針です。932の実ホスト/ACS経由、端末入力・IMEは未確認です。1399等の303補助文字保持は独立数値資料で検証します。

旧Nodeの819=Windows1252、932/943の読取り専用WHATWG表、encoding_rsによる補正経路は撤去済みです。旧観測は履歴資料であり、現在のtext APIや結果の合格基準ではありません。コード/dataの通知は[Unicode](../../licenses/Unicode-3.0.txt)と[icu-data](../../licenses/Unicode-icu-data-3.0.txt)、同梱metadataにあります。


strict変換は保存用textと別の契約です。`encoded_len`/`decoded_len`で必要byte数を調べ、`encode_into`/`decode_into`でcaller所有sliceへ書きます。UTF16は指定endian、BOMは本文、NELをLFへ変えず、UTF8出力長はscalar数ではなくbyte数です。不正/未定義・置換・best-fit、容量不足は出力を変更せず固定errorにします。固定長padding/予算/消去ownerは呼ぶ側の責務です。allocation無しの保証をtest専用allocatorでも検証します。

raw CodecのSBCS値とmixed制御は[ACS scalar/shift数値資料](../../contracts/ebcdic/acs-scalar-shift.json)に基づきます。mixed930/939はE1↔Euro、290/1027の単独SBCSにはEuroを追加しません。SO/SIのscalar lookupとstream制御は別で、mixedのSB modeはSOだけ、DB modeはSIだけを制御とし、pair後半はdataです。strictは完全な値として閉じないshiftと不正pairを拒否しますが、通常Codecの末尾や未知値可視化と同一ではありません。

ACS同梱jt400のhostserver値と、acshod2のHOD CodePage/stream converterは役割が異なります。HODが930/939のEuroをspace/FFFDに落とす観測をraw値へ移さず、有効な文字情報を保持します。表示用katakana/latin helperとterminal parserの制御規則は別です。ただし共有scalarを通る930/939 E1の端末表示もEuroとなり、HODの空白置換への限定した情報保持の例外です。根拠・差・未確認は[現在の決定](../../.aidev/works/20261116-native-hostserver-program/01-pure-program/decisions.md) D3/D5、各taskの検証は同workのverificationにあります。
