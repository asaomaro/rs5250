# native製品の公開境界と残り

新規利用者向けの製品であり、旧NodeのREST/WS/MCP/TS API・保存形式・初回移行は実装契約ではありません。必要になった変換は別programとし、今回は作りません。[現設計](../../.aidev/works/20261115-native-fresh-install/design.md)を正典とします。

| 境界 | 現在の範囲 / 後続 |
|---|---|
| HTTP | loopbackの`GET /healthz`は`{"status":"ok"}`。既存Vueをビルドした`ui/dist`を配信。旧bootstrap APIと未知`/api/*`は404 |
| WS / MCP | 製品機能は未実装。旧型witnessや旧schemaとの一致を現在の実装と数えない |
| TN / SCS | pure Rustの交渉・印字処理。Session/transport/アプリへの結線は後続 |
| hostserver / HLLAPI等 | 必要機能を新しいRust APIとして設計・実装する。旧Node package/TS公開名を引き継ぐ要件にはしない。外部標準の境界は各機能の設計で確定 |

起動例は`cargo run -p ts5250-server -- --web-root ui/dist`です。`ui/dist`はBunによるNodeなしビルド（`bun ui/build.ts`）で生成します。製品起動にNode.jsは不要です。

[contracts/api](../../contracts/api/README.md)の旧登録・宣言・観測数はアーカイブです。旧5初期API比較やWS witnessは通常試験の合格条件から外します。新機能の認可・秘密・所有・wire/stateの検証は、その機能を実装するworkで定義します。
