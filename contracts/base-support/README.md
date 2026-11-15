# base共有機能のnative試験と履歴

現在は装置属性・keepalive・socket説明・フォント候補・immutable loggerをnative試験で検証します。String messageと`LogContext`の不変snapshot、一つのoptional sinkが公開契約です。Any/live bindings・factory・UTF16 messageの旧APIはありません。

```sh
cargo test -p ts5250-base --all-targets --offline --locked
```

[APIと制約](../../docs/reference/base-support-compatibility.md)、[fresh-install T1結果](../../.aidev/works/20261115-native-fresh-install/task-results.md)を参照してください。Linux/Windows各12件はbase package全体の数で、子logger probeのscenarioや観測行数を重複加算しません。

旧`fixtures.json`の装置identity・logger52操作/70events・tagged UTF16/undefined/number等はアーカイブです。通常試験の入力・合格基準ではなく、旧公開型やJS objectを新製品で再現する約束もありません。Node採取器は隔離reference資料で、製品build/testから呼びません。

装置属性の保存数値根拠は[旧ACS証拠](../../.aidev/works/20261114-native-base-support/acs-evidence.json)です。host接続や全aliasの有効ACS UI設定を今回検証したという意味ではありません。
