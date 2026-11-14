# TN5250 wireの合成契約

通常のRust製品・build・testは、原版、Node.js、ACSを起動しません。このディレクトリは原版の観測と、ACS事実・明示設計から作った独立目標を分けて保存します。実資格情報・実機本文・識別子は含めません。

| ファイル | 内容 |
|---|---|
| [fixtures.json](fixtures.json) | 原版pure moduleの6,428件の旧観測。変更しないbaseline |
| [corrections.json](corrections.json) | 12family・6,495case・36,358checkの独立目標 |
| [scope-overrides.json](scope-overrides.json) | 旧観測を変えず、environment-wire:74だけ比較分類を改訂 |
| [environment-targets.json](environment-targets.json) | 保存UTF16 ENVの6scenarioを全frameで比較する追加目標 |

check数は比較するpropertyの定義数であり、全件の製品合格数ではありません。実施範囲は[検証記録](../../.aidev/works/20261114-native-tn5250-wire/test-result.md)、公開APIと未完了範囲は[互換性文書](../../docs/reference/tn5250-wire-compatibility.md)を参照してください。

## 原版baseline

原版commitは `c4b69ea4dd84aedf6a016b81a8656806d6867157`。Node runtimeと133個のsrc/dist/宣言/package指紋をJSON内に保存しています。ファイルは19,250,258byte、SHA-256は次の値です。

```text
52707ae4ed21d1d3e2fac7ae4f6f1a68043d6cec6ae108a22bd99db7fc0b460a
```

| family | 観測件数 |
|---|---:|
| protocol | 1,513 |
| device | 167 |
| vocabulary | 415 |
| nvt_startup | 2,132 |
| environment | 85 |
| telnet | 2,116 |

保存分類は `original_replay` 5,659、`intentional_correction` 676、`js_observation` 93です。D23のoverride後のliteral原版比較は5,658件で、1件を独立補正として扱います。旧値・元scope・採取器は変更しません。

- `original_replay`: Rustのtyped入口に対応する旧結果を比較する対象
- `intentional_correction`: 旧結果を残し、独立目標と判断へ結び付ける対象。旧結果へ一致させる指示ではありません
- `js_observation`: 動的callback/prototype/宣言外number等のJS固有観測。Rust型へ黙ってcastせず保存し、将来のadapter境界へ残します

文字列・object keyはraw UTF16 unit配列、JS numberは16桁hexのIEEE754 `bits`を正典とします。負零・非finite・NaN payload、欠落/undefined/nullを区別します。arrayのRLEはlengthと順序付きrunsを持ち、展開・再tagの往復を検査します。typed arrayは明示投影します。任意prototypeやfunction identity全体の再現契約ではありません。

原版Telnetの通常1,451traceは送信frame・byte・順序を加工せず比較します。Promise resolve/reject直後の39観測点はmicrotask前のcaller snapshotとして対応させ、Rust complete後状態は別に直接assertします。transport-closeはcaller操作の記録です。独立目標が既に束ねている隣接Sendだけ比較時に結合し、原版frame比較と実event予算の直接assertには適用しません（D26/D27）。

## 独立目標と観測の出所

[設計](../../.aidev/works/20261114-native-tn5250-wire/design.md)と[判断D2〜D29](../../.aidev/works/20261114-native-tn5250-wire/decisions.md)が原版との差・情報保持例外・安全境界を定義します。corrections内の参照は匿名ACS観測の指紋へ結び付きます。ACSのコード・コメントや配布物は同梱しません。

目標はoption、frame、NVT、device、printer、ENV、mode下降、継続、auth lifetime、resource/dispatch、Unicode、config/Debugを扱います。分割variantや反復数をunique case数へ加算しません。token generation枯渇の保存unresolved記録は残し、製品のprivate seamでProtocolError・閉鎖・buffer解放を検査しています。

D23のENV未知名byte16、D25のFailed SUBSPWのVALUE印は、根拠を確認して独立目標の誤りを訂正したものです。原版fixtureを書換えてRustの期待値を作ったものではありません。

## 試験と再採取

依存crateを取得済みなら、リポジトリルートで実行します。integration testが実行するprobeは事前buildが必要です。不在をskip/passにしません。

```sh
cargo build -p ts5250-tn5250 --examples --offline --locked
cargo test -p ts5250-tn5250 --all-targets --offline --locked
```

原版の参照環境だけで、Node 26と元commitのcompiled distを用意して明示再採取します。

```sh
node reference/tn5250-wire-oracle/generate.mjs ../ts5250 /tmp/tn5250-wire-new-snapshot
cmp contracts/tn5250-wire/fixtures.json /tmp/tn5250-wire-new-snapshot/fixtures.json
```

出力の親は既存、出力先自体は未作成で、原版の外を指定します。既存先・symlink/aliasを拒否し、全計算成功前には出力先を作りません。最小環境でpure compiled moduleだけを呼び、前後のsource指紋、所有元の依存解決、tag往復、matrix件数を検査します。復元/投影/serializerの故障は採取器の失敗であり、原版例外として保存しません。非秘密の固定乱数と制御したPromiseを使い、別採取2組の全byte一致も確認しました。

採取器はfixtureだけを生成し、独立目標を再生成しません。runtime/sourceが変わった場合は差を点検し、既存baselineを無条件に置換しないでください。Nodeはこの隔離したreference作業に限定します。
