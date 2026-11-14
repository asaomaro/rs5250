# 公開境界の契約baseline

移行元の実登録・型宣言・合成応答をJSONへ保存しています。通常のRust試験は保存済みデータだけを読み、Node.jsも移行元も起動しません。

| ファイル | 採取した事実 | 検証の限界 |
|---|---|---|
| surfaces.json | HTTP登録12構成、86入口、MCP50ツールのschemas、package16個のentry、server公開名、HLLAPI定数とdispatch | 一覧やschemaだけでは実行互換を証明しません |
| ws-declarations.json | client23/server26 variant、275型node、TypeChecker代入101例 | 宣言上の受理です。handlerや実機の成功とは別です |
| fixtures.json | 初期API5、HTTP40、WS17、純粋境界42、MCP6、HLLAPI30の合成実行例 | 実ホスト、印刷、転送、全payloadは未検証です |

3ファイルのmetadataは同一です。原版commit、採取環境のバージョン、参照したソースと宣言の相対path/SHA-256を保持します。coverageに観測種別と残りを保持し、入口だけの項目を成功扱いしません。

## 通常の検証

```sh
cargo test -p ts5250-server --offline --locked
```

既存Rustサーバーと実応答を比較する範囲は空構成の `/healthz`、`/api/me`、`/api/version`、`/api/systems`、`/api/sessions-config` です。他の試験は保存済み契約の整合性と宣言witnessを検査します。本番WS validatorではありません。

## 参照環境での再採取

これは旧Node環境専用の手順です。移行元の依存とコンパイル済みdistを用意して明示実行します。製品のビルド・起動・通常試験から呼びません。

```sh
node reference/api-oracle/generate.mjs ../ts5250 /tmp/ts5250-api-snapshot-a
node reference/api-oracle/generate.mjs ../ts5250 /tmp/ts5250-api-snapshot-b
cmp /tmp/ts5250-api-snapshot-a/surfaces.json /tmp/ts5250-api-snapshot-b/surfaces.json
cmp /tmp/ts5250-api-snapshot-a/ws-declarations.json /tmp/ts5250-api-snapshot-b/ws-declarations.json
cmp /tmp/ts5250-api-snapshot-a/fixtures.json /tmp/ts5250-api-snapshot-b/fixtures.json
```

出力先は毎回未作成の新しいdirectoryにします。親directoryは既存で、移行元の外に置きます。既存出力先やbaselineへの直接上書きは拒否します。採取結果・差分・出所・秘密非混入を確認した後だけ、3 JSONを一組でbaselineへ反映します。既存の利用者設定や.envは採取対象にしません。合成設定は専用一時領域だけで作り、通信の試行があれば採取を失敗させます。

NodeはJSONの孤立surrogateを受理しますが、Rustのserde_json::Valueは拒否します。この差はraw入力をASCII escapeで保持し、未解決事項として残しています。置換文字による情報損失で一致させません。TS公開名の一覧もclassメンバー全体やRustとのバイナリ互換を保証しません。

[移行範囲と後続担当](../../docs/reference/api-contract-coverage.md)を参照してください。
