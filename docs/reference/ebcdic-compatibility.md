# Rust文字変換の互換範囲

原版 `packages/ebcdic` のpure関数を `crates/ebcdic` へ移植しています。出所・数値表・合成契約は `contracts/ebcdic/README.md`、一次資料確認は `20261114-native-ebcdic/research.md` にあります。

| 領域 | 対応 |
|---|---|
| 通常codec | SBCS37/273/290/1027、混在930/939/1399、alias931/5035→939、5026→930 |
| 純DBCS | 16684と300。1399 DBCS表を共有し、300のdecode5/encode10差分だけを適用 |
| 表示 | katakana/latin、カタカナCCSID判定、290の8字集合、catalog13候補 |
| テキスト | EBCDIC通常codec、819、OEM850/437/1252/5348、UTF8、UTF16 BE/LE別名、decode専用932/943 |

公開文字表現は生UTF16 unitです。SBCS/OEMのencodeはunitごと、混在/純DBCSは有効な対をcode pointへまとめて置換数を数えます。UTF16 encodeは生unitを保持し、UTF8 encodeは原版TextEncoderと同じUSV変換を行います。UTF decodeはfatal、対応BOMだけを除去し、opposite BOMでendianを変えません。NELの優勢判定と書戻しはEBCDICだけです。InvalidTextは意味で比較し、engine固有の文言はfixtureの版情報と一緒に保持します。

## 原版から明示的に修正した情報損失

原版1399/16684/300の文字列decodeは303補助文字を下位16bitへ切詰めます。Rust版は表の完全なcode pointをUTF16対へ展開します。例: B342はU+2000B、UTF16 D840 DC0Bであり、旧出力000Bへ切詰めません。

根拠はworkのacs-evidence.json/acs-probe.md。ACS CodePageの1399/JIS2004有効設定と、別経路のJIS2004 converterで303/303がUnicode表と一致しました。IBM実装のコード/コメントは持ち帰らず、数値と設定・手順だけを記録しています。全303件の旧出力と修正出力を試験で区別します。

## 原版ICUと標準候補の差

Node26.13.1/ICU78.3の819は全256byteがWindows1252表と一致します。単純Latin1として再生成しません。ShiftJISはencoding_rs0.8.44のstrict decode後に制御001A→001C、001C→007F、007F→001Aを補正し、U+0080を拒否することで原版と全pair一致を確認しました。追加のseed5252・4096連結列でも差0でした。これは保存を提供する変換ではなく、932/943の読取り専用契約です。

## 検証範囲と残り

契約15試験は原版の全byte/pair、encode CP、合成入力に基づきます。UCM1399の25合成行は原版と同様に未対応としてmetadataへ保持しています。ACSのJIS2004無効設定、raw converterの不正shift拒否、実画面parserの回復は別の観測で、端末全設定/実機の互換を合格にはしていません。カタカナのAPL等の設定例外は呼出し側の責務です。

TSのclass/table型をRustの型でバイナリ互換とみなさず、外部TS提供形態の詳細は親T13へ残します。実ホスト、IME、画面編集、SCS、baseの残り、全フロントエンドのNode排除は未完了です。通常Rust試験は参照Nodeを呼びません。

crate自身のコード/dataはApache-2.0 AND Unicode-3.0です。normal依存encoding_rs0.8.44は(Apache-2.0 OR MIT) AND BSD-3-Clauseで、配布の依存通知は親T14でも確認します。現在のcrateはI/O/ロガー/設定を持ちません。
