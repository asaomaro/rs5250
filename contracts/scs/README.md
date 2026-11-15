# SCSのnative試験と独立数値目標

現在の契約は[String/charのmodelとHTML](../../docs/reference/scs-compatibility.md)です。旧glyph・旧unit/tag入力・旧HTML shapeの受付や全面比較は撤去済みで、通常build/testはNode・旧repo・ACSを起動しません。

```sh
cargo build -p ts5250-scs --examples --offline --locked
cargo test -p ts5250-scs --all-targets --offline --locked
```

| 現在の通常試験入力 | 検証する意味 |
|---|---|
| [native-command-targets.json](../../crates/scs/tests/data/native-command-targets.json) | 独立SCS命令・本文・倍率・paint・制御境界の247 checks |
| [native-eof-targets.json](../../crates/scs/tests/data/native-eof-targets.json) | 1,132 EOF入力の処理済みprefixと次ジョブ/SPCC |
| 直接定義したnative例 | scalar対応raw、§ab↔vｱｲ、混在/補助文字/上書き、UTF8予算、罫線・有限値・履歴・escape |

旧物理raw配列の15比較は新raw期待へ機械変換せず除外しました。公開rawはUnicode scalarごとのSBCS byteとして直接期待を定義し、全命令/EOF corpusでもrow/char数整合を確認します。paintのraw/columnsは印字の物理情報です。

fresh-install T4はLinux/Windows各19 Rust試験と両OS4case/85stepのnative GUIが成功しました。vector/check数をcargo件数へ足しません。[結果と条件](../../.aidev/works/20261115-native-fresh-install/task-results.md)に失敗run・再測定・未確認範囲を記録しています。

このdirectoryの旧fixtures/corrections/eof-correctionsとreference採取器は履歴資料です。独立ACSの有用なbyte/命令目標は上記nativeデータへ出所付きで引き継ぎ、旧JSON shapeの再生を通常試験の目的にはしません。過去の1,653 decoder/729 report/50 HTML等の件数やJS scopeは現在の公開契約ではありません。

過去の原典・数値根拠は[旧SCS work](../../.aidev/works/20261114-native-scs/research.md)に残します。実帳票本文・識別子・配布jar/sourceは含めません。実ホスト・実印刷・IME・アプリ結線・macOSの完了を示す資料ではありません。
