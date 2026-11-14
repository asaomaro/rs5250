# 公開境界と移行の残り

出所は `contracts/api/` の3 JSONと `20261114-native-api-contracts/research.md` です。契約baselineの確定とRust実装の完成を別に記録します。

| 境界 | 保存した範囲 | 後続の実装・検証 |
|---|---|---|
| HTTP | 12登録構成、86 unique method/path（REST73、health1、WS1、MCP1、middleware2、static7、fallback1）、代表的な認可・設定入力・初期応答 | T7設定移行、T13全handler/payload/認可・秘密・互換試験 |
| WS | client23/server26宣言、275 nodes、101代入witness、17 handler実行例と42純粋境界例 | T10〜T12の端末実装、T13全message・状態・wire表現 |
| MCP | 実SDK tools/listの50 input/46 output schemas、registrar26+24、6安全な呼出し | T11実サービス、T13全ツール・stdio・HTTP transport・認可 |
| HLLAPI | HF34/HRC18定数、dispatch22 case、30未接続/strict入力例 | T13接続後の機能、ABI、外部クライアント |
| TS/package | manifests16、entry/bin、server named value51/type94 | T13各提供形態・公開メンバーの詳細契約と代替入口、T14配布 |

MCPのoutput未宣言4ツールは未宣言のままです。isErrorの結果を正常outputへ当てはめません。WSの省略・null・falseを区別し、TypeCheckerの受理とruntimeの受理を同一視しません。JSON孤立surrogateのNode/Rust差はT13でwire表現を設計するまで未解決です。

現時点で原版応答とRustの実HTTPを比較するのは空構成の初期5APIだけです。実ホスト・サインオン・端末編集・全REST payload・classメンバー・TS実行APIの互換性は、このbaselineで合格にはしていません。各JSON内のcoverageが未観測項目を保持します。既存の原版実機成功はRust端末の成功を意味しません。

親T8は互換境界・出所・言語非依存baseline・後続担当の整理として完了し、機能別の契約拡充と実行互換はT7/T9〜T14へ継続します。Rustサーバー/デスクトップの製品依存へ参照Nodeを戻しません。フロントエンドのビルド/試験を含むNode排除は引き続き未完了です。
