# 文字コードの数値資料とnative契約

通常試験はnative API・byte/Unicode mapping・失敗と置換を検証します。Nodeや参照環境は起動しません。[API](../../docs/reference/ebcdic-compatibility.md)と[fresh-install T2](../../.aidev/works/20261115-native-fresh-install/task-results.md)を参照してください。

```sh
cargo test -p ts5250-ebcdic --all-targets --offline --locked
```

## 現在使うデータ

`fixtures.json`は過去の観測も含みますが、通常の[charset試験](../../crates/ebcdic/tests/contracts.rs)はSBCS/DBCS数値表、pair、encode方向、300差分、補助文字の数値を選択して使います。旧Nodeのtext結果・公開型・JSON shapeへの一致は要求しません。directory全体が通常試験から独立したアーカイブという意味ではありません。

保存用APIはString/&str、raw UTF16はlower protocol codecの必要箇所だけです。819はLatin1 identity、932/943は別々のIBM UCMから生成した読み書き表です。encoding_rs・旧819表・旧読取り専用ShiftJIS補正経路は撤去しました。

## IBM932/943表の再生成

通常buildは同梱binaryを使います。再生成するときだけ、次の公開数値資料を用意してPythonを明示実行します。

- `ibm-932_P120-1999.ucm`
- `ibm-943_P130-1999.ucm`

```sh
python3 scripts/generate-ebcdic-tables.py /path/to/ucm /tmp/new-mbcs-tables
```

出力先は未作成directoryです。生成器はinput名・SHA・構文を検査し、decodeはflag0/3、encodeは0/1でroundtrip優先とします。4 binaryとmetadataを生成し、既存出力への上書きは拒否します。これは932/943専用で、全EBCDIC/OEM表を再生成するコマンドではありません。Node oracleもruntime通信も不要です。

[metadata-mbcs.json](../../crates/ebcdic/src/data/metadata-mbcs.json)にsource hash/方向/asset/generator hashがあります。表は昇順u32 LE key/value、byte sequence keyは長さとBE byte値を組み合わせます。Unicode/IBMの通知と出所を維持し、vendor codeやUCM原文を同梱しません。

旧全byte/pair件数・Node/ICU版・切詰め結果の記録は履歴です。303補助文字の完全保持など、必要なmapping事実はnative試験で維持します。932の実ホスト/ACS経由は未確認です。


## ACSの有効scalarとmixed state

[acs-scalar-shift.json](acs-scalar-shift.json)は実ACS同梱jt400へ独立helperから与えた合成scalar/byte/shiftの数値事実です。Sourceの名前/構造やcreativeなcode/table表現をコピーせず、2fresh JVMの一致とscopeを記録しています。通常試験はこのJSONだけを使い、ACS/Java/Nodeを起動しません。以前のUCM数値基準も保持し、有効SO/SI・mixed Euroの差だけを明示したoracleで訂正します。Sourceが未知byteをSUBへ潰す箇所まで一律に模倣せず、raw未知値の可視化/strict拒否を維持します。

HOD CodePageの表示置換・raw HOD stream converterの例外とhostserver converterの結果は同一ではありません。比較根拠は[子work verification](../../.aidev/works/20261116-native-hostserver-program/01-pure-program/verification/t6-hod-scalar-source.json)です。DBCS全表やACS全設定・実機全体の一致をこの資料から宣言しません。
